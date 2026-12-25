use serde::Serialize;

/// Unified error type crossing the Tauri/REST boundary.
///
/// `field_errors` carries per-field validation messages so the frontend
/// form store can map them back onto inputs (spec §7.3).
#[derive(Debug, thiserror::Error)]
pub enum BantoError {
    #[error("resource not found: {resource}/{id}")]
    NotFound { resource: String, id: String },

    #[error("validation failed")]
    Validation { field_errors: Vec<FieldError> },

    /// Client-caused malformed request that is not per-field validation:
    /// e.g. an unknown filter column, a non-array operand for an `in`
    /// filter, or an unsupported filter value type (see
    /// `banto-storage`'s `list_query`). Maps to HTTP 400, distinct from
    /// `Validation` (422, form field errors) and `Other` (500, a real
    /// server-side failure the client cannot fix by changing its request).
    #[error("bad request: {0}")]
    BadRequest(String),

    #[error("unauthorized")]
    Unauthorized,

    /// The caller is authenticated but their role does not permit this
    /// action (spec §10/M10 RBAC), e.g. a `viewer` calling a mutating
    /// endpoint or a non-`admin` calling user-management routes. Distinct
    /// from `Unauthorized` (no/invalid session at all), which is a 401.
    #[error("forbidden")]
    Forbidden,

    /// Optimistic-lock failure (Issue #638): the record changed since the
    /// caller read it (the `version` it sent is not the current one). Maps to
    /// HTTP 409. `current` carries the record as it is now (the service's
    /// wire shape, e.g. an `Item`), so the client can show what the other
    /// side changed without another round trip; `None` when the service has
    /// nothing to show.
    #[error("conflict: {message}")]
    Conflict {
        message: String,
        current: Option<serde_json::Value>,
    },

    /// An internal failure: the database, or anything else whose text was
    /// written by a library or the OS rather than for the person at the screen.
    /// The text stays in `Display` (a CLI and the startup log print it), but it
    /// never leaves the process in a response: [`ErrorBody`] carries a fixed
    /// sentence with a correlation id instead, and the text goes to stderr with
    /// the same id (Issue #1328, [`report_internal`]).
    #[error("storage error: {0}")]
    Storage(String),

    /// A sentence written for the person at the screen (a refusal, what to do
    /// next). It is sent as is, so it must not carry a library's or the OS's
    /// error text: build `Storage` for that, or put
    /// [`BantoError::public_text`] of the cause into the sentence.
    #[error("{0}")]
    Other(String),
}

impl BantoError {
    /// This error's text as it may be shown outside the process. `Storage`
    /// gives the fixed sentence of [`report_internal`] (and writes the record:
    /// call it once per failure); every other kind gives its `Display`.
    /// For a sentence that quotes its cause: `format!("...（{}）", err.public_text())`.
    pub fn public_text(&self) -> String {
        match self {
            BantoError::Storage(_) => report_internal(self),
            other => other.to_string(),
        }
    }
}

/// Write one line about an internal failure to stderr (ADR-0004) and return
/// the sentence that stands for it in a response: `internal error (id: 1a2b3c4d)`.
/// The id is the only link between the two; it is not a secret and proves
/// nothing. Call once per failure - each call is one line and a new id.
///
/// What the line never carries: line breaks (one failure is one line), the
/// credentials of a connection URL (`scheme://user:pass@host` is written as
/// `scheme://***@host`) and a `password=` value. What it keeps: the kind of
/// failure, the SQLSTATE / SQLite code and the names of tables and constraints
/// (`banto_storage::storage_error` decides what of a database error gets here).
pub fn report_internal(detail: &dyn std::fmt::Display) -> String {
    let id = correlation_id();
    emit(&record_line(&id, &detail.to_string()));
    internal_error_message(&id)
}

/// The sentence a response carries for an internal failure. Its shape is a
/// contract with `packages/admin-core/src/errors.ts`, which reads the id out
/// of it to show its own sentence in the display language.
fn internal_error_message(id: &str) -> String {
    format!("internal error (id: {id})")
}

fn record_line(id: &str, detail: &str) -> String {
    format!("banto: internal error id={id}: {}", sanitize_record(detail))
}

/// Eight hex digits. Not for authentication, so it need not be unguessable;
/// it only has to be unlikely to repeat, also across restarts: the time, the
/// process id and a counter go through std's randomly keyed hasher (no new
/// dependency, conventions section 3).
fn correlation_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQUENCE: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(nanos);
    hasher.write_u32(std::process::id());
    hasher.write_u32(SEQUENCE.fetch_add(1, Ordering::Relaxed));
    format!("{:08x}", hasher.finish() as u32)
}

/// Longest record text kept (in characters); the rest is cut with a mark.
const MAX_RECORD_CHARS: usize = 2000;

/// The redaction every line of a diagnostic record goes through (Issue #1328,
/// #1332): the credentials of a connection URL (`scheme://user:pass@host` ->
/// `scheme://***@host`) and a `password=` value (-> `password=***`). Nothing
/// else changes, and a text that already went through it comes back the same,
/// so a log writer can apply it to lines [`report_internal`] already wrote.
pub fn redact_secrets(text: &str) -> String {
    redact_password_values(&redact_url_credentials(text))
}

fn sanitize_record(detail: &str) -> String {
    let redacted = redact_secrets(detail);
    let mut out = String::with_capacity(redacted.len());
    let mut last_was_space = false;
    let mut count = 0usize;
    for c in redacted.chars() {
        let c = if c.is_control() || c.is_whitespace() {
            ' '
        } else {
            c
        };
        if c == ' ' && last_was_space {
            continue;
        }
        if count == MAX_RECORD_CHARS {
            out.push_str(" ...(truncated)");
            break;
        }
        last_was_space = c == ' ';
        out.push(c);
        count += 1;
    }
    out.trim().to_string()
}

/// `scheme://user:pass@host/...` -> `scheme://***@host/...`. Everything up to
/// the last `@` of the token goes, so a password with `/` or `@` in it goes
/// too (an `@` later in the URL takes the host with it: too much is fine).
fn redact_url_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("://") {
        let (head, tail) = rest.split_at(pos + 3);
        out.push_str(head);
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`'))
            .unwrap_or(tail.len());
        let token = &tail[..end];
        match token.rfind('@') {
            Some(at) => {
                out.push_str("***");
                out.push_str(&token[at..]);
            }
            None => out.push_str(token),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// `password=secret` (a key/value connection string) -> `password=***`. The
/// value may be quoted (`'a b'`, with `\\` escaping the next character) and the
/// `=` may have spaces around it. A quote that never closes takes the rest.
fn redact_password_values(text: &str) -> String {
    const KEY: &str = "password";
    // ASCII lowercasing keeps every byte offset.
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    while let Some(found) = lower[from..].find(KEY) {
        let key_end = from + found + KEY.len();
        let Some(value) = text[key_end..].trim_start().strip_prefix('=') else {
            out.push_str(&text[from..key_end]);
            from = key_end;
            continue;
        };
        let value = value.trim_start();
        let value_start = text.len() - value.len();
        out.push_str(&text[from..value_start]);
        out.push_str("***");
        from = value_start + password_value_len(value);
    }
    out.push_str(&text[from..]);
    out
}

/// Bytes of the value at the start of `value`, its quotes included. A
/// backslash escapes the next character, quoted or not.
fn password_value_len(value: &str) -> usize {
    let quote = value.chars().next().filter(|c| matches!(c, '\'' | '"'));
    let mut chars = value.char_indices().skip(usize::from(quote.is_some()));
    while let Some((at, c)) = chars.next() {
        match quote {
            _ if c == '\\' => {
                chars.next();
            }
            Some(quote) if c == quote => return at + c.len_utf8(),
            None if c.is_whitespace() || matches!(c, '&' | ';' | '"' | '\'') => return at,
            _ => {}
        }
    }
    value.len()
}

thread_local! {
    static CAPTURE: std::cell::RefCell<Option<Vec<String>>> =
        const { std::cell::RefCell::new(None) };
}

fn emit(line: &str) {
    CAPTURE.with(|capture| {
        if let Some(lines) = capture.borrow_mut().as_mut() {
            lines.push(line.to_string());
        }
    });
    eprintln!("{line}");
}

/// For tests: keeps the lines [`report_internal`] writes on this thread while
/// it lives (they still go to stderr), so a test can match the id in a
/// response against the id in the record. Not part of the supported API.
#[doc(hidden)]
pub struct InternalRecordCapture(());

impl InternalRecordCapture {
    pub fn start() -> Self {
        CAPTURE.with(|capture| *capture.borrow_mut() = Some(Vec::new()));
        InternalRecordCapture(())
    }

    /// The lines written on this thread since `start`.
    pub fn lines(&self) -> Vec<String> {
        CAPTURE.with(|capture| capture.borrow().clone().unwrap_or_default())
    }
}

impl Drop for InternalRecordCapture {
    fn drop(&mut self) {
        CAPTURE.with(|capture| *capture.borrow_mut() = None);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

/// Serialized form sent to the frontend. Tauri command handlers and REST
/// handlers must both produce this shape.
///
/// Converting a `BantoError::Storage` writes its text to stderr and puts a
/// fixed sentence with a correlation id in `message` (Issue #1328,
/// [`report_internal`]): convert an error once, when it is answered.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ErrorBody {
    NotFound {
        resource: String,
        id: String,
    },
    Validation {
        field_errors: Vec<FieldError>,
    },
    BadRequest {
        message: String,
    },
    Unauthorized,
    Forbidden,
    /// `current` is left out of the wire body when the service had nothing
    /// to send (`packages/admin-core/src/errors.ts`: `current?`).
    Conflict {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        current: Option<serde_json::Value>,
    },
    Storage {
        message: String,
    },
    Other {
        message: String,
    },
}

impl From<&BantoError> for ErrorBody {
    fn from(err: &BantoError) -> Self {
        match err {
            BantoError::NotFound { resource, id } => ErrorBody::NotFound {
                resource: resource.clone(),
                id: id.clone(),
            },
            BantoError::Validation { field_errors } => ErrorBody::Validation {
                field_errors: field_errors.clone(),
            },
            BantoError::BadRequest(message) => ErrorBody::BadRequest {
                message: message.clone(),
            },
            BantoError::Unauthorized => ErrorBody::Unauthorized,
            BantoError::Forbidden => ErrorBody::Forbidden,
            BantoError::Conflict { message, current } => ErrorBody::Conflict {
                message: message.clone(),
                current: current.clone(),
            },
            // Issue #1328: the text of an internal failure stays on the
            // server. This is the one place a public body is made (REST's
            // `ApiError` and Tauri's `Serialize` both come here), so the
            // record is written here, once per body.
            BantoError::Storage(_) => ErrorBody::Storage {
                message: report_internal(err),
            },
            BantoError::Other(message) => ErrorBody::Other {
                message: message.clone(),
            },
        }
    }
}

impl Serialize for BantoError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ErrorBody::from(self).serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The wire shape (`tag = "kind"`, snake_case) is a contract with the
    /// frontend (`packages/admin-core/src/errors.ts` `ErrorBody`). A rename
    /// or a `rename_all` change here would silently break the provider layer;
    /// pin every variant so it fails loudly at test time instead.
    #[test]
    fn error_body_wire_shape_matches_frontend() {
        let cases = [
            (
                BantoError::NotFound {
                    resource: "items".into(),
                    id: "1".into(),
                },
                json!({ "kind": "not_found", "resource": "items", "id": "1" }),
            ),
            (
                BantoError::Validation {
                    field_errors: vec![FieldError {
                        field: "name".into(),
                        message: "required".into(),
                    }],
                },
                json!({
                    "kind": "validation",
                    "field_errors": [{ "field": "name", "message": "required" }],
                }),
            ),
            (
                BantoError::BadRequest("unknown filter field: x".into()),
                json!({ "kind": "bad_request", "message": "unknown filter field: x" }),
            ),
            (BantoError::Unauthorized, json!({ "kind": "unauthorized" })),
            (BantoError::Forbidden, json!({ "kind": "forbidden" })),
            (
                BantoError::Conflict {
                    message: "changed".into(),
                    current: Some(json!({ "id": 1, "version": 3 })),
                },
                json!({
                    "kind": "conflict",
                    "message": "changed",
                    "current": { "id": 1, "version": 3 },
                }),
            ),
            (
                BantoError::Conflict {
                    message: "changed".into(),
                    current: None,
                },
                json!({ "kind": "conflict", "message": "changed" }),
            ),
            (
                BantoError::Other("boom".into()),
                json!({ "kind": "other", "message": "boom" }),
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(serde_json::to_value(&err).unwrap(), expected);
        }
    }

    fn id_of(message: &str) -> &str {
        let id = message
            .strip_prefix("internal error (id: ")
            .and_then(|rest| rest.strip_suffix(')'))
            .unwrap_or_else(|| panic!("not the fixed sentence: {message}"));
        assert_eq!(id.len(), 8, "{message}");
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()), "{message}");
        id
    }

    /// Issue #1328: what Tauri sends (`Serialize`) and what REST sends
    /// (`ErrorBody::from`) for a `Storage` is the fixed sentence, and the
    /// text is in the record under the same id - one line per body.
    #[test]
    fn storage_body_is_the_fixed_sentence_and_the_record_has_the_text() {
        let err = BantoError::Storage(
            "error returned from database: UNIQUE constraint failed: items.name".into(),
        );
        let capture = InternalRecordCapture::start();
        let wire = serde_json::to_value(&err).unwrap();
        let lines = capture.lines();
        drop(capture);

        assert_eq!(wire["kind"], "storage");
        let message = wire["message"].as_str().unwrap();
        assert!(!message.contains("UNIQUE"), "{message}");
        let id = id_of(message);
        assert_eq!(wire.as_object().unwrap().len(), 2, "no new field: {wire}");

        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(
            lines[0],
            format!(
                "banto: internal error id={id}: storage error: error returned from database: \
                 UNIQUE constraint failed: items.name"
            )
        );

        // The same shape through the other door.
        let ErrorBody::Storage { message } = ErrorBody::from(&err) else {
            panic!("expected a storage body");
        };
        id_of(&message);
        // A CLI still prints the cause.
        assert!(err.to_string().contains("UNIQUE constraint failed"));
    }

    /// A sentence written for the reader is sent as it is, and is not a
    /// record: `Other` is how a refusal tells the user what to do.
    #[test]
    fn other_keeps_its_sentence_and_writes_no_record() {
        let err = BantoError::Other("最後の管理者を降格・削除することはできません".into());
        let capture = InternalRecordCapture::start();
        let wire = serde_json::to_value(&err).unwrap();
        assert_eq!(
            wire,
            json!({ "kind": "other", "message": "最後の管理者を降格・削除することはできません" })
        );
        assert_eq!(err.public_text(), err.to_string());
        assert!(capture.lines().is_empty());
    }

    #[test]
    fn public_text_of_a_storage_error_hides_the_text() {
        let err = BantoError::Storage("no such table: items".into());
        let capture = InternalRecordCapture::start();
        let text = err.public_text();
        let id = id_of(&text).to_string();
        let lines = capture.lines();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains(&format!("id={id}: ")), "{lines:?}");
        assert!(lines[0].contains("no such table: items"));
    }

    #[test]
    fn ids_differ_between_failures() {
        let ids: std::collections::HashSet<String> = (0..200).map(|_| correlation_id()).collect();
        assert!(ids.len() >= 199, "ids repeat: {}", ids.len());
    }

    #[test]
    fn the_record_is_one_line_without_credentials() {
        let line = record_line(
            "00000000",
            "error with configuration: postgres://banto:s3cr/et@db.local:5432/app\r\n  \
             host=db password=hunter2 user=banto\tPASSWORD=Other;x",
        );
        assert!(!line.contains('\n') && !line.contains('\r') && !line.contains('\t'));
        assert!(!line.contains("s3cr"), "{line}");
        assert!(!line.contains("//banto"), "{line}");
        assert!(!line.contains("hunter2"), "{line}");
        assert!(!line.contains("Other"), "{line}");
        assert!(line.contains("postgres://***@db.local:5432/app"), "{line}");
        assert!(
            line.contains("password=*** user=banto PASSWORD=***;x"),
            "{line}"
        );
    }

    #[test]
    fn a_quoted_password_is_dropped_whole() {
        for (input, expected) in [
            ("password='hunter 2' user=banto", "password=*** user=banto"),
            (
                "password=\"hunter 2\";user=banto",
                "password=***;user=banto",
            ),
            (r"password='hun\'ter' user=banto", "password=*** user=banto"),
            (
                "Password = 'hunter2' user=banto",
                "Password = *** user=banto",
            ),
            ("password='hunter2 user=banto", "password=***"),
            ("password= user=banto", "password= ***"),
            (r"password=abc\ def user=banto", "password=*** user=banto"),
            (r"password=abc\", "password=***"),
        ] {
            assert_eq!(sanitize_record(input), expected, "{input}");
        }
        // Not a key/value pair: a sentence about a password is kept.
        assert_eq!(
            sanitize_record("password authentication failed for user \"banto\""),
            "password authentication failed for user \"banto\""
        );
    }

    #[test]
    fn a_url_without_credentials_and_plain_text_are_kept() {
        assert_eq!(
            sanitize_record("open http://127.0.0.1:8080/api failed: 接続できません"),
            "open http://127.0.0.1:8080/api failed: 接続できません"
        );
    }

    #[test]
    fn redacting_twice_changes_nothing_more() {
        let line = "connect postgres://app:s3cret@db:5432/x password='a b' password=p1 \tend";
        let once = redact_secrets(line);
        assert_eq!(
            once,
            "connect postgres://***@db:5432/x password=*** password=*** \tend"
        );
        assert_eq!(redact_secrets(&once), once);
    }

    #[test]
    fn a_long_record_is_cut() {
        let line = sanitize_record(&"あ".repeat(MAX_RECORD_CHARS + 50));
        assert!(line.ends_with("...(truncated)"));
        assert_eq!(
            line.chars().filter(|c| *c == 'あ').count(),
            MAX_RECORD_CHARS
        );
    }
}
