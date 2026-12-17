//! Message overrides (Issue #1266, ADR-0044): the screen texts an admin
//! replaced at run time, stored per (locale, key).
//!
//! The service knows nothing about one app's catalog. The wiring hands it
//! (conventions §2, ADR-0044 decision 7):
//!
//! - a [`MessageCatalog`]: the standard texts (`messages/<locale>.json`);
//! - which locales a save accepts ([`AcceptedLocales`]);
//! - key prefixes that can never be overridden
//!   ([`MessageOverridesService::with_excluded_prefixes`], ADR-0044
//!   decision 9: the texts of the screen that edits the overrides).
//!
//! Like every service here it does not know about actors, RBAC, HTTP or the
//! audit log. The writes return what changed ([`MessageOverrideChange`]) and
//! the wiring records it with [`message_overrides_audit_detail`].
//!
//! # A text is a plain string
//!
//! Only `{name}` is substituted (ADR-0044 decision 2). A **placeholder** is,
//! everywhere in this module, a match of the regular expression
//! `\{([A-Za-z_][A-Za-z0-9_]*)\}` (ASCII only), found left to right without
//! overlap ([`placeholder_names`]). Any other brace is an ordinary character.
//!
//! # The fingerprint
//!
//! The screen keeps the overrides it last read, and a build of the screen
//! must not use overrides written for another set of keys and placeholders
//! (ADR-0044 decision 4). Both sides compute the same value from the base
//! locale's catalog ([`catalog_fingerprint`]):
//!
//! 1. take every key that does not start with `$` (the `$schema` entry) and
//!    whose value is a string (a message with variants cannot be overridden);
//! 2. sort the keys by Unicode code point (the same as the byte order of
//!    their UTF-8; in JavaScript compare code points, not UTF-16 units - the
//!    two only differ for keys outside the BMP);
//! 3. for each key write one line: the key, a TAB (U+0009), the key's
//!    placeholder names without duplicates, sorted the same way and joined
//!    with `,` (nothing when there are none), and a LF (U+000A);
//! 4. the fingerprint is the SHA-256 of the UTF-8 of those lines, as
//!    lowercase hexadecimal.
//!
//! The standard TEXTS are not part of it: rewording a text does not
//! invalidate a stored override (it only marks it
//! [`MessageOverrideStatus::SourceChanged`]).
//!
//! # Table
//!
//! `message_overrides` is the app's (conventions §11): migration
//! `0018_message_overrides.sql` (the joiner set's `0007`). The tests here
//! re-state it (`message_overrides/tests.rs` `DDL`).
//!
//! # Added languages
//!
//! An app can let its admin add display languages besides the catalog's
//! (ADR-0044, stage 4): [`MessageOverridesService::with_languages`]. The list
//! of them is the table `message_languages` (migration
//! `0019_message_languages.sql`, the joiner set's `0008`); their texts are
//! ordinary rows of `message_overrides`. See [`languages`] for the rules.
//! A service that does not call `with_languages` never reads that table.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use banto_core::{BantoError, FieldError};
use banto_storage::Db;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::audit::diff::diff_paths_clipped;

pub mod languages;
pub use languages::{
    canonical_language_code, message_language_audit_detail, MessageLanguage, MessageLanguageChange,
    MessageLanguageList, MessageLanguageProblem, MessageLanguageRow, MessageLanguageSettings,
    MessageLanguagesDelivery, PublishedMessageLanguage, MAX_LANGUAGE_NAME_CHARS,
    MAX_MESSAGE_LANGUAGES,
};

/// The most characters (Unicode scalar values) of one override text.
///
/// Why 2,000: the longest standard text of the template is about 1,100
/// characters (an English help paragraph), and a translation runs up to
/// about 1.5 times its source. The limit also bounds what the
/// unauthenticated read (`GET /api/message-overrides`) can be made to
/// return: every text of every locale is in that one answer.
pub const MAX_OVERRIDE_TEXT_CHARS: usize = 2_000;

/// The most entries of one [`MessageOverridesService::save`].
///
/// Why 5,000: one save must be able to carry a whole locale (the template
/// has about 1,700 keys; an import in ADR-0044's later stage sends one
/// locale at a time), with room for an app that has three times as many.
/// The whole save is one transaction, so this also bounds how long the
/// database's single writer is held.
pub const MAX_OVERRIDES_PER_SAVE: usize = 5_000;

/// The most bytes of one [`MessageOverridesService::save`], counted as the
/// JSON array of its entries (what the screen sends).
///
/// Why 1,500,000: REST refuses a body over 2 MiB (axum's default) before the
/// service sees it, and Tauri has no such limit. Below it, the same save is
/// taken or refused on both paths (conventions §1). A whole locale of the
/// template is about 0.2 MB.
pub const MAX_SAVE_BYTES: usize = 1_500_000;

/// The most bytes of a locale code (RFC 5646 section 4.4.1 recommends room
/// for 35 characters).
pub const MAX_LOCALE_LEN: usize = 35;

/// The most bytes of a key in a reset. A save needs no such limit (the key
/// must be in the catalog); a reset also removes rows whose key has gone, so
/// it takes any key, and this keeps the audit row's `entity_id` small.
pub const MAX_KEY_LEN: usize = 256;

/// The most problems one refused save lists (the rest is only counted, in
/// the last entry).
pub const MAX_REPORTED_PROBLEMS: usize = 100;

/// The placeholder names of `text`, without duplicates, sorted by code point
/// (see the module doc for what a placeholder is).
pub fn placeholder_names(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut names = BTreeSet::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'{' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < bytes.len()
            && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
            && !(end == start && bytes[end].is_ascii_digit())
        {
            end += 1;
        }
        if end > start && end < bytes.len() && bytes[end] == b'}' {
            // ASCII only between the braces, so the slice is on char bounds.
            names.insert(text[start..end].to_string());
            i = end + 1;
        } else {
            i += 1;
        }
    }
    names.into_iter().collect()
}

/// The fingerprint of a catalog (see the module doc for the rule). `entries`
/// are `(key, standard text)` of the BASE locale; keys that start with `$`
/// are skipped, the order does not matter.
pub fn catalog_fingerprint<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let sorted: BTreeMap<&str, &str> = entries
        .into_iter()
        .filter(|(key, _)| !key.starts_with('$'))
        .collect();
    let mut hasher = Sha256::new();
    for (key, text) in sorted {
        hasher.update(key.as_bytes());
        hasher.update(b"\t");
        hasher.update(placeholder_names(text).join(",").as_bytes());
        hasher.update(b"\n");
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What a stored text is recognised by ([`MessageOverrideRow::revision`]):
/// the first 16 hexadecimal digits of its SHA-256. Short on purpose - a save
/// sends one per entry next to the texts, within the same request limit.
fn text_revision(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Is `locale` shaped like a BCP 47 tag? Only the shape is looked at, so any
/// language can be added later (ADR-0044 decision 3): a first subtag of 2 to
/// 8 ASCII letters, then any number of `-` + 1 to 8 ASCII letters or digits,
/// at most [`MAX_LOCALE_LEN`] bytes in all. Case is kept as given (`pt-BR`
/// and `pt-br` are different locales, as they are for the screen).
pub fn is_well_formed_locale(locale: &str) -> bool {
    if locale.len() > MAX_LOCALE_LEN {
        return false;
    }
    let mut subtags = locale.split('-');
    let Some(first) = subtags.next() else {
        return false;
    };
    (2..=8).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_alphabetic())
        && subtags.all(|subtag| {
            (1..=8).contains(&subtag.len()) && subtag.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

#[derive(Debug)]
struct CatalogInner {
    base_locale: String,
    /// locale -> key -> standard text (no `$` keys).
    texts: BTreeMap<String, BTreeMap<String, String>>,
    /// key -> placeholder names, from the base locale.
    placeholders: BTreeMap<String, Vec<String>>,
    fingerprint: String,
}

/// The standard texts of an app: one `key -> text` map per locale, and which
/// locale is the base (the one the keys, the placeholders and the
/// fingerprint are taken from - Paraglide's `baseLocale`).
///
/// Cheap to clone (the maps are behind an `Arc`).
#[derive(Debug, Clone)]
pub struct MessageCatalog {
    inner: Arc<CatalogInner>,
}

impl MessageCatalog {
    /// Build a catalog from the JSON text of `messages/<locale>.json` files
    /// (the inlang message format the template uses: one flat object). A key
    /// whose value is not a string (a message with variants, e.g. plurals)
    /// is left out: it cannot be overridden. `sources` are `(locale, json)`; `base_locale` must be
    /// one of them. Keys that start with `$` (`$schema`) are skipped.
    ///
    /// An error (the build of the app is wrong, not a request): JSON that
    /// does not parse or is not an object, a
    /// key with a TAB or a line break (it would make the fingerprint's lines
    /// ambiguous), a malformed or repeated locale, a missing base locale.
    pub fn from_json(base_locale: &str, sources: &[(&str, &str)]) -> Result<Self, BantoError> {
        let mut texts = BTreeMap::new();
        for (locale, source) in sources {
            if !is_well_formed_locale(locale) {
                return Err(catalog_error(format!("locale `{locale}` is malformed")));
            }
            let parsed: Map<String, Value> = serde_json::from_str(source)
                .map_err(|err| catalog_error(format!("{locale}: {err}")))?;
            let mut map = BTreeMap::new();
            for (key, value) in parsed {
                if key.starts_with('$') {
                    continue;
                }
                if key.is_empty() || key.chars().any(char::is_control) {
                    return Err(catalog_error(format!(
                        "{locale}: key {key:?} is empty or has a control character"
                    )));
                }
                // A message with variants (plurals) is not a string: it keeps
                // working on the screen, it just cannot be overridden.
                if let Value::String(text) = value {
                    map.insert(key, text);
                }
            }
            if texts.insert(locale.to_string(), map).is_some() {
                return Err(catalog_error(format!("locale `{locale}` is given twice")));
            }
        }
        let Some(base) = texts.get(base_locale) else {
            return Err(catalog_error(format!(
                "the base locale `{base_locale}` has no catalog"
            )));
        };
        let placeholders = base
            .iter()
            .map(|(key, text)| (key.clone(), placeholder_names(text)))
            .collect();
        let fingerprint = catalog_fingerprint(base.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        Ok(Self {
            inner: Arc::new(CatalogInner {
                base_locale: base_locale.to_string(),
                texts,
                placeholders,
                fingerprint,
            }),
        })
    }

    /// The fingerprint of the base locale's keys and placeholders (module
    /// doc).
    pub fn fingerprint(&self) -> &str {
        &self.inner.fingerprint
    }

    pub fn base_locale(&self) -> &str {
        &self.inner.base_locale
    }

    /// The locales that have a catalog, sorted.
    pub fn locales(&self) -> Vec<&str> {
        self.inner.texts.keys().map(String::as_str).collect()
    }

    /// Is `locale` one of the catalog's own (compared exactly)?
    pub fn has_locale(&self, locale: &str) -> bool {
        self.inner.texts.contains_key(locale)
    }

    /// The keys (of the base locale), sorted by code point.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.inner.placeholders.keys().map(String::as_str)
    }

    /// Is `key` a key of the base locale?
    pub fn contains_key(&self, key: &str) -> bool {
        self.inner.placeholders.contains_key(key)
    }

    /// The placeholder names of `key` (the base locale's), or `None` for an
    /// unknown key.
    pub fn placeholders(&self, key: &str) -> Option<&[String]> {
        self.inner.placeholders.get(key).map(Vec::as_slice)
    }

    /// The standard text of `key` as `locale` shows it: that locale's own,
    /// else the base locale's (a locale without a catalog, or a key its
    /// catalog lacks, falls back like the screen does). `None` for an unknown
    /// key.
    pub fn standard_text(&self, locale: &str, key: &str) -> Option<&str> {
        if !self.contains_key(key) {
            return None;
        }
        self.inner
            .texts
            .get(locale)
            .and_then(|texts| texts.get(key))
            .or_else(|| self.inner.texts[&self.inner.base_locale].get(key))
            .map(String::as_str)
    }

    /// Where the locales disagree with the base locale: a key only one side
    /// has, or a key whose placeholder names differ. Empty for a consistent
    /// catalog. One line per finding (`<locale>: <key>: <what>`), sorted - a
    /// test of the app asserts this is empty.
    pub fn inconsistencies(&self) -> Vec<String> {
        let base = &self.inner.texts[&self.inner.base_locale];
        let mut out = Vec::new();
        for (locale, texts) in &self.inner.texts {
            if *locale == self.inner.base_locale {
                continue;
            }
            for key in base.keys().filter(|key| !texts.contains_key(*key)) {
                out.push(format!("{locale}: {key}: missing"));
            }
            for (key, text) in texts {
                match self.inner.placeholders.get(key) {
                    None => out.push(format!("{locale}: {key}: not in the base locale")),
                    Some(expected) => {
                        let found = placeholder_names(text);
                        if found != *expected {
                            out.push(format!(
                                "{locale}: {key}: placeholders {{{}}} but the base locale has {{{}}}",
                                found.join(","),
                                expected.join(",")
                            ));
                        }
                    }
                }
            }
        }
        out.sort();
        out
    }
}

fn catalog_error(message: String) -> BantoError {
    BantoError::Other(format!("message catalog: {message}"))
}

/// Which locales a save accepts. The shape ([`is_well_formed_locale`]) is
/// checked either way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcceptedLocales {
    /// Only these (compared exactly). What [`MessageOverridesService::new`]
    /// starts with: the catalog's own locales.
    Listed(Vec<String>),
    /// Any well-formed locale (an app that lets its admin add languages,
    /// ADR-0044 decision 3).
    AnyWellFormed,
}

/// The state of one stored row against the catalog as it is now (ADR-0044
/// decision 8). Only [`Active`](Self::Active) and
/// [`SourceChanged`](Self::SourceChanged) rows are served to the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MessageOverrideStatus {
    /// In use, nothing to look at.
    Active,
    /// In use, but the standard text is no longer the one the override was
    /// written against (`sourceText` != `standardText`): worth a look.
    SourceChanged,
    /// Not served: the catalog has no such key any more.
    MissingKey,
    /// Not served: the override's placeholder names are not the key's (the
    /// screen shows the standard text instead).
    PlaceholderMismatch,
    /// Not served: the key is under a prefix the app excludes from overrides
    /// (it became excluded after the row was saved).
    Excluded,
}

impl MessageOverrideStatus {
    /// Is a row in this state part of what the screen is served?
    pub fn is_served(self) -> bool {
        matches!(self, Self::Active | Self::SourceChanged)
    }
}

/// One stored row with its state, for the admin's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageOverrideRow {
    pub locale: String,
    pub key: String,
    /// The override.
    pub text: String,
    /// Recognises `text`: a save may name the revision it means to replace
    /// ([`MessageOverridesService::save_if_unchanged`]). Compare it only.
    pub revision: String,
    /// The standard text when the override was saved.
    pub source_text: String,
    /// The standard text now ([`MessageCatalog::standard_text`]); `null` when
    /// the key has gone.
    pub standard_text: Option<String>,
    pub status: MessageOverrideStatus,
    pub updated_at: String,
    pub updated_by: String,
}

/// The admin's list: every stored row, sorted by locale then key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageOverrideList {
    pub fingerprint: String,
    pub rows: Vec<MessageOverrideRow>,
    /// Per locale that has at least one row: what its texts are recognised
    /// by (`languages::texts_revision`), computed from the SAME `rows` of
    /// this answer, so the two always agree. The removal of an added
    /// language names the value it saw here; a locale without a row is not
    /// in the table (the value for "no texts" is the empty string).
    pub texts_revisions: BTreeMap<String, String>,
}

/// What the screen is served (it is public: the login screen reads it too).
/// `overrides` is locale -> key -> text and holds only rows that are
/// [served](MessageOverrideStatus::is_served); a locale without such a row is
/// left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageOverridesDelivery {
    pub fingerprint: String,
    pub overrides: BTreeMap<String, BTreeMap<String, String>>,
}

/// The answer of a save, the same on REST and Tauri: how many texts were
/// written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MessageOverridesSaved {
    pub saved: usize,
}

/// The answer of a reset (of one text or of a locale), the same on REST and
/// Tauri: how many rows were removed. `0` = there was nothing to reset (not
/// an error, and not audited).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MessageOverridesRemoved {
    pub removed: usize,
}

/// One entry of a save.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageOverrideInput {
    pub locale: String,
    pub key: String,
    pub text: String,
}

/// Why an entry of a save is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageOverrideProblem {
    MalformedLocale,
    LocaleNotAccepted,
    UnknownKey,
    ExcludedKey,
    EmptyText,
    TextTooLong,
    /// The text holds a NUL (PostgreSQL's `TEXT` cannot store one).
    InvalidCharacter,
    /// `missing`: names the standard text has and the override lacks;
    /// `extra`: the other way round.
    PlaceholderMismatch {
        missing: Vec<String>,
        extra: Vec<String>,
    },
    /// The same (locale, key) is in the save more than once.
    Duplicate,
}

impl MessageOverrideProblem {
    /// A stable word for the problem (for a caller that shows its own text).
    pub fn code(&self) -> &'static str {
        match self {
            Self::MalformedLocale => "malformed_locale",
            Self::LocaleNotAccepted => "locale_not_accepted",
            Self::UnknownKey => "unknown_key",
            Self::ExcludedKey => "excluded_key",
            Self::EmptyText => "empty_text",
            Self::TextTooLong => "text_too_long",
            Self::InvalidCharacter => "invalid_character",
            Self::PlaceholderMismatch { .. } => "placeholder_mismatch",
            Self::Duplicate => "duplicate",
        }
    }

    /// The sentence of the `validation` error (Japanese, like every
    /// server-made message; ADR-0044 "対象に含めないもの").
    pub fn message(&self) -> String {
        match self {
            Self::MalformedLocale => "言語コードの形が正しくありません".to_string(),
            Self::LocaleNotAccepted => "この言語の文言は変更できません".to_string(),
            Self::UnknownKey => "この文言のキーはありません".to_string(),
            Self::ExcludedKey => "この文言は変更できません".to_string(),
            Self::EmptyText => {
                "文言を入力してください（標準へ戻すときは「標準へ戻す」を使います）".to_string()
            }
            Self::TextTooLong => {
                format!("文言は{MAX_OVERRIDE_TEXT_CHARS}文字までにしてください")
            }
            Self::InvalidCharacter => "文言に使えない文字が含まれています".to_string(),
            Self::PlaceholderMismatch { missing, extra } => {
                let mut parts = Vec::new();
                if !missing.is_empty() {
                    parts.push(format!("足りない: {}", braced(missing)));
                }
                if !extra.is_empty() {
                    parts.push(format!("余分: {}", braced(extra)));
                }
                format!("差し込み名が標準の文言と合いません（{}）", parts.join("、"))
            }
            Self::Duplicate => "同じ言語とキーの組が 2 回あります".to_string(),
        }
    }
}

fn braced(names: &[String]) -> String {
    names
        .iter()
        .map(|name| format!("{{{name}}}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A refused entry of a save: its position, what it named, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageOverrideIssue {
    pub index: usize,
    pub locale: String,
    pub key: String,
    pub problem: MessageOverrideProblem,
}

/// What a write did to one (locale, key). `before: None` = there was no
/// override; `after: None` = it was reset to the standard text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageOverrideChange {
    pub locale: String,
    pub key: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// Audit `detail` of one write (a save, or a reset of one text or of a
/// locale): `{ count, changes, changesTruncated? }`, the same on REST and
/// Tauri (conventions §1).
///
/// - `count`: how many (locale, key) the write touched.
/// - `changes`: `{ field, before, after }` per text whose value changed,
///   `field` = `/<locale>/<key>` (a JSON Pointer, `~` and `/` escaped), a
///   side without an override is `null`. Bounded like a config publish's
///   ([`diff_paths_clipped`]: at most 100 entries and 32 KiB, long texts
///   cut); `changesTruncated: true` when entries were dropped.
///
/// A save that re-states the stored text (an admin confirming a text after
/// the standard one changed) counts but has no `changes` entry.
pub fn message_overrides_audit_detail(changes: &[MessageOverrideChange]) -> Value {
    let mut before = Map::new();
    let mut after = Map::new();
    for change in changes {
        for (doc, side) in [(&mut before, &change.before), (&mut after, &change.after)] {
            // The locale's object on BOTH sides: one that is on one side
            // only would be a single entry carrying every text of it.
            let texts = doc
                .entry(change.locale.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            if let (Some(texts), Some(text)) = (texts.as_object_mut(), side) {
                texts.insert(change.key.clone(), Value::String(text.clone()));
            }
        }
    }
    let clipped = diff_paths_clipped(&Value::Object(before), &Value::Object(after), &[]);
    let mut detail = json!({ "count": changes.len(), "changes": clipped.changes });
    if clipped.truncated {
        detail["changesTruncated"] = json!(true);
    }
    detail
}

/// `updated_at` is TEXT in both backends (the migrations' own default).
fn now_sql(db: &Db) -> &'static str {
    match db {
        Db::Sqlite(_) => "datetime('now')",
        #[cfg(feature = "postgres")]
        Db::Postgres(_) => "now()::text",
    }
}

type StoredRow = (String, String, String, String, String, String);

const STORED_ROWS_SQL: &str = "SELECT locale, key, text, source_text, updated_at, updated_by \
                               FROM message_overrides ORDER BY locale, key";

/// The service (module doc). Cheap to clone.
#[derive(Clone)]
pub struct MessageOverridesService {
    db: Db,
    catalog: MessageCatalog,
    accepted: Arc<AcceptedLocales>,
    excluded_prefixes: Arc<[String]>,
    /// [`Self::with_languages`]: the table `message_languages` is in use.
    languages: bool,
}

impl MessageOverridesService {
    /// A service that accepts the catalog's own locales and excludes no key.
    pub fn new(db: Db, catalog: MessageCatalog) -> Self {
        let accepted =
            AcceptedLocales::Listed(catalog.locales().into_iter().map(str::to_string).collect());
        Self {
            db,
            catalog,
            accepted: Arc::new(accepted),
            excluded_prefixes: Arc::from(Vec::new()),
            languages: false,
        }
    }

    /// Let the admin add display languages (module doc "Added languages";
    /// the rules are in [`languages`]). The database must have the table
    /// `message_languages`. From then on:
    ///
    /// - a save accepts the catalog's locales and the added languages, and
    ///   nothing else ([`Self::with_accepted_locales`] is not looked at);
    /// - [`Self::delivery`] serves the texts of the catalog's locales and of
    ///   the PUBLISHED languages only;
    /// - the `*_language` methods and [`Self::delivery_with_languages`] work.
    ///
    /// Without this call nothing changes and the table is never read.
    pub fn with_languages(mut self) -> Self {
        self.languages = true;
        self
    }

    /// Was [`Self::with_languages`] called?
    pub fn languages_enabled(&self) -> bool {
        self.languages
    }

    /// Replace which locales a save accepts.
    pub fn with_accepted_locales(mut self, accepted: AcceptedLocales) -> Self {
        self.accepted = Arc::new(accepted);
        self
    }

    /// Keys that start with one of these can never be overridden: a save of
    /// one is refused, and a row of one is not served (ADR-0044 decision 9 -
    /// the way back to the standard texts must not be editable away). An
    /// empty prefix is ignored (it would exclude everything).
    pub fn with_excluded_prefixes<I, S>(mut self, prefixes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.excluded_prefixes = prefixes
            .into_iter()
            .map(Into::into)
            .filter(|prefix| !prefix.is_empty())
            .collect();
        self
    }

    pub fn catalog(&self) -> &MessageCatalog {
        &self.catalog
    }

    fn is_excluded(&self, key: &str) -> bool {
        self.excluded_prefixes
            .iter()
            .any(|prefix| key.starts_with(prefix.as_str()))
    }

    fn accepts(&self, locale: &str) -> bool {
        match self.accepted.as_ref() {
            AcceptedLocales::Listed(locales) => locales.iter().any(|l| l == locale),
            AcceptedLocales::AnyWellFormed => true,
        }
    }

    fn status_of(
        &self,
        locale: &str,
        key: &str,
        text: &str,
        source_text: &str,
    ) -> MessageOverrideStatus {
        let Some(expected) = self.catalog.placeholders(key) else {
            return MessageOverrideStatus::MissingKey;
        };
        if self.is_excluded(key) {
            return MessageOverrideStatus::Excluded;
        }
        if placeholder_names(text) != expected {
            return MessageOverrideStatus::PlaceholderMismatch;
        }
        if self.catalog.standard_text(locale, key) != Some(source_text) {
            return MessageOverrideStatus::SourceChanged;
        }
        MessageOverrideStatus::Active
    }

    async fn stored_rows(&self) -> Result<Vec<StoredRow>, BantoError> {
        match &self.db {
            Db::Sqlite(pool) => sqlx::query_as(STORED_ROWS_SQL).fetch_all(pool).await,
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => sqlx::query_as(STORED_ROWS_SQL).fetch_all(pool).await,
        }
        .map_err(banto_storage::storage_error)
    }

    /// Every stored row with its state (for the admin's screen).
    pub async fn list(&self) -> Result<MessageOverrideList, BantoError> {
        let stored = self.stored_rows().await?;
        let mut by_locale: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
        for (locale, key, text, _, _, _) in &stored {
            by_locale
                .entry(locale.as_str())
                .or_default()
                .push((key.as_str(), text.as_str()));
        }
        let texts_revisions = by_locale
            .into_iter()
            .map(|(locale, texts)| (locale.to_string(), languages::texts_revision(texts)))
            .collect();
        let rows = stored
            .into_iter()
            .map(
                |(locale, key, text, source_text, updated_at, updated_by)| MessageOverrideRow {
                    status: self.status_of(&locale, &key, &text, &source_text),
                    standard_text: self
                        .catalog
                        .standard_text(&locale, &key)
                        .map(str::to_string),
                    revision: text_revision(&text),
                    locale,
                    key,
                    text,
                    source_text,
                    updated_at,
                    updated_by,
                },
            )
            .collect();
        Ok(MessageOverrideList {
            fingerprint: self.catalog.fingerprint().to_string(),
            rows,
            texts_revisions,
        })
    }

    /// What the screen is served: the rows in use, per locale, and the
    /// fingerprint. Rows whose key has gone, whose placeholders do not fit,
    /// or whose key is excluded are left out (the screen then shows the
    /// standard text). The locale is NOT filtered by [`AcceptedLocales`]: that
    /// list is about what may be saved.
    ///
    /// With [`Self::with_languages`] the texts of a locale that is neither
    /// the catalog's nor a PUBLISHED language are left out too (anybody can
    /// read this, and a language in preparation is not shown). The shape of
    /// the answer is the same either way; the list of the published
    /// languages comes with [`Self::delivery_with_languages`].
    pub async fn delivery(&self) -> Result<MessageOverridesDelivery, BantoError> {
        if self.languages {
            let delivery = self.delivery_with_languages().await?;
            return Ok(MessageOverridesDelivery {
                fingerprint: delivery.fingerprint,
                overrides: delivery.overrides,
            });
        }
        let mut overrides: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for (locale, key, text, source_text, _, _) in self.stored_rows().await? {
            if self
                .status_of(&locale, &key, &text, &source_text)
                .is_served()
            {
                overrides.entry(locale).or_default().insert(key, text);
            }
        }
        Ok(MessageOverridesDelivery {
            fingerprint: self.catalog.fingerprint().to_string(),
            overrides,
        })
    }

    /// The entries a save would refuse, in the order given (nothing is
    /// read from or written to the database). One problem per entry: the
    /// first that applies, in the order of [`MessageOverrideProblem`]'s
    /// variants.
    ///
    /// With [`Self::with_languages`] a well-formed locale that is not the
    /// catalog's passes here: whether it is an added language is only known
    /// inside the save's transaction, which refuses it the same way
    /// ([`MessageOverrideProblem::LocaleNotAccepted`]).
    pub fn check(&self, entries: &[MessageOverrideInput]) -> Vec<MessageOverrideIssue> {
        self.check_against(entries, None)
    }

    /// [`Self::check`], and with `languages` (the codes of the added
    /// languages, [`Self::with_languages`] only) what a save refuses: a
    /// locale that is neither the catalog's nor one of them.
    fn check_against(
        &self,
        entries: &[MessageOverrideInput],
        languages: Option<&BTreeSet<String>>,
    ) -> Vec<MessageOverrideIssue> {
        let mut seen = BTreeSet::new();
        let mut issues = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let problem = self.problem_of(entry, languages).or_else(|| {
                (!seen.insert((entry.locale.as_str(), entry.key.as_str())))
                    .then_some(MessageOverrideProblem::Duplicate)
            });
            if let Some(problem) = problem {
                issues.push(MessageOverrideIssue {
                    index,
                    locale: entry.locale.clone(),
                    key: entry.key.clone(),
                    problem,
                });
            }
        }
        issues
    }

    fn problem_of(
        &self,
        entry: &MessageOverrideInput,
        languages: Option<&BTreeSet<String>>,
    ) -> Option<MessageOverrideProblem> {
        use MessageOverrideProblem as P;
        if !is_well_formed_locale(&entry.locale) {
            return Some(P::MalformedLocale);
        }
        let accepted = if self.languages {
            self.catalog.has_locale(&entry.locale)
                || languages.is_none_or(|languages| languages.contains(&entry.locale))
        } else {
            self.accepts(&entry.locale)
        };
        if !accepted {
            return Some(P::LocaleNotAccepted);
        }
        let Some(expected) = self.catalog.placeholders(&entry.key) else {
            return Some(P::UnknownKey);
        };
        if self.is_excluded(&entry.key) {
            return Some(P::ExcludedKey);
        }
        if entry.text.trim().is_empty() {
            return Some(P::EmptyText);
        }
        if entry.text.chars().count() > MAX_OVERRIDE_TEXT_CHARS {
            return Some(P::TextTooLong);
        }
        if entry.text.contains('\0') {
            return Some(P::InvalidCharacter);
        }
        let found = placeholder_names(&entry.text);
        if found != expected {
            return Some(P::PlaceholderMismatch {
                missing: expected
                    .iter()
                    .filter(|n| !found.contains(n))
                    .cloned()
                    .collect(),
                extra: found
                    .iter()
                    .filter(|n| !expected.contains(n))
                    .cloned()
                    .collect(),
            });
        }
        None
    }

    /// Refuses a save that was prepared against another catalog
    /// (`conflict`). `fingerprint` is the one the caller's texts were
    /// checked with - the screen always sends its build's, so a tab left open
    /// while the server was updated cannot save; `None` (a caller that does
    /// not say) passes. Both wirings call this before [`Self::save`]; the
    /// catalog of a running service never changes, so there is no gap between.
    pub fn check_fingerprint(&self, fingerprint: Option<&str>) -> Result<(), BantoError> {
        match fingerprint {
            Some(theirs) if theirs != self.catalog.fingerprint() => Err(BantoError::Conflict {
                message: "画面とサーバーの版が違うため、保存できません".to_string(),
                current: None,
            }),
            _ => Ok(()),
        }
    }

    /// Save one or more overrides: all of them, or none.
    ///
    /// Refused as a whole (`validation`, nothing written) when the save is
    /// empty or over [`MAX_OVERRIDES_PER_SAVE`] or [`MAX_SAVE_BYTES`] (field
    /// `entries`), or when
    /// any entry has a problem ([`Self::check`]): one field error per refused
    /// entry, `field` = `<locale>/<key>` (both cut to a short length),
    /// `message` = why. At most [`MAX_REPORTED_PROBLEMS`] are listed.
    ///
    /// Each row stores the text, the standard text as it is now
    /// (`source_text` - so saving a text again also marks it as looked at)
    /// and `updated_by` (a display name; the wiring passes the session's).
    /// Returns one change per entry, in the order given. Saves run one after
    /// the other: the last one wins, and its `before` is what it replaced.
    pub async fn save(
        &self,
        entries: &[MessageOverrideInput],
        updated_by: &str,
    ) -> Result<Vec<MessageOverrideChange>, BantoError> {
        self.save_if_unchanged(entries, None, updated_by).await
    }

    /// [`Self::save`] for a caller that showed somebody what it will replace.
    ///
    /// `replaces` has one value per entry, in the same order: the
    /// [`MessageOverrideRow::revision`] of the row as it was shown, or `None`
    /// when there was no row. They are compared inside the save's own
    /// transaction; when any of them is not what is stored now, nothing is
    /// written (`conflict`). Rows the save does not name do not matter.
    /// A list of another length is a `validation` error (field `replaces`).
    pub async fn save_if_unchanged(
        &self,
        entries: &[MessageOverrideInput],
        replaces: Option<&[Option<String>]>,
        updated_by: &str,
    ) -> Result<Vec<MessageOverrideChange>, BantoError> {
        if replaces.is_some_and(|replaces| replaces.len() != entries.len()) {
            return Err(BantoError::Validation {
                field_errors: vec![FieldError {
                    field: "replaces".to_string(),
                    message: "replaces は entries と同じ数にしてください".to_string(),
                }],
            });
        }
        if entries.is_empty() {
            return Err(entries_error("保存する文言がありません".to_string()));
        }
        if entries.len() > MAX_OVERRIDES_PER_SAVE {
            return Err(entries_error(format!(
                "一度に保存できるのは{MAX_OVERRIDES_PER_SAVE}件までです"
            )));
        }
        let bytes = serde_json::to_vec(entries)
            .map_err(|err| BantoError::Other(err.to_string()))?
            .len();
        if bytes > MAX_SAVE_BYTES {
            return Err(save_too_large_error());
        }
        let issues = self.check(entries);
        if !issues.is_empty() {
            if self.languages {
                // Refused either way: name the locales that are not
                // languages too, as a service without languages would.
                let languages = self.language_codes().await?;
                return Err(issues_error(&self.check_against(entries, Some(&languages))));
            }
            return Err(issues_error(&issues));
        }

        let dialect = self.db.dialect();
        // AssertSqlSafe: only `dialect.placeholder(n)` and `now_sql` (both
        // fixed strings of this crate) are interpolated; values are bound.
        let select = format!(
            "SELECT text FROM message_overrides WHERE locale = {} AND key = {}",
            dialect.placeholder(1),
            dialect.placeholder(2),
        );
        let upsert = format!(
            "INSERT INTO message_overrides (locale, key, text, source_text, updated_by, updated_at) \
             VALUES ({}, {}) \
             ON CONFLICT (locale, key) DO UPDATE SET text = excluded.text, \
             source_text = excluded.source_text, updated_by = excluded.updated_by, \
             updated_at = excluded.updated_at",
            dialect.placeholders(5),
            now_sql(&self.db),
        );
        // With `with_languages`: the locales that must be added languages.
        // Each is read inside the transaction (PostgreSQL: with a row lock,
        // so a removal of the language waits for this save and then removes
        // these rows too; SQLite: `BEGIN IMMEDIATE` already keeps every
        // other writer out), so no text is left without its language.
        let added_locales: BTreeSet<&str> = if self.languages {
            entries
                .iter()
                .map(|entry| entry.locale.as_str())
                .filter(|locale| !self.catalog.has_locale(locale))
                .collect()
        } else {
            BTreeSet::new()
        };
        let language_exists = format!(
            "SELECT code FROM message_languages WHERE code = {}{}",
            dialect.placeholder(1),
            languages::row_lock_sql(&self.db, "FOR SHARE"),
        );
        let mut changes = Vec::with_capacity(entries.len());
        // The two arms differ only in the pool's type (conventions §2).
        macro_rules! write_all {
            ($tx:ident) => {{
                let mut languages = BTreeSet::new();
                for locale in &added_locales {
                    let found: Option<(String,)> =
                        sqlx::query_as(sqlx::AssertSqlSafe(language_exists.clone()))
                            .bind(*locale)
                            .fetch_optional(&mut *$tx)
                            .await
                            .map_err(banto_storage::storage_error)?;
                    languages.extend(found.map(|(code,)| code));
                }
                if languages.len() != added_locales.len() {
                    $tx.rollback().await.map_err(banto_storage::storage_error)?;
                    return Err(issues_error(
                        &self.check_against(entries, Some(&languages)),
                    ));
                }
                for (index, entry) in entries.iter().enumerate() {
                    let source = self
                        .catalog
                        .standard_text(&entry.locale, &entry.key)
                        .unwrap_or_default();
                    let before: Option<(String,)> =
                        sqlx::query_as(sqlx::AssertSqlSafe(select.clone()))
                            .bind(&entry.locale)
                            .bind(&entry.key)
                            .fetch_optional(&mut *$tx)
                            .await
                            .map_err(banto_storage::storage_error)?;
                    let stored = before.as_ref().map(|(text,)| text_revision(text));
                    if replaces.is_some_and(|replaces| replaces[index] != stored) {
                        $tx.rollback().await.map_err(banto_storage::storage_error)?;
                        return Err(BantoError::Conflict {
                            message: "確認したあとで変わった文言があるため、保存していません"
                                .to_string(),
                            current: None,
                        });
                    }
                    sqlx::query(sqlx::AssertSqlSafe(upsert.clone()))
                        .bind(&entry.locale)
                        .bind(&entry.key)
                        .bind(&entry.text)
                        .bind(source)
                        .bind(updated_by)
                        .execute(&mut *$tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                    changes.push(MessageOverrideChange {
                        locale: entry.locale.clone(),
                        key: entry.key.clone(),
                        before: before.map(|(text,)| text),
                        after: Some(entry.text.clone()),
                    });
                }
                $tx.commit().await.map_err(banto_storage::storage_error)?;
            }};
        }
        match &self.db {
            Db::Sqlite(pool) => {
                // IMMEDIATE: the transaction reads before it writes, and a
                // deferred one cannot be upgraded once another writer got in.
                let mut tx = pool
                    .begin_with("BEGIN IMMEDIATE")
                    .await
                    .map_err(banto_storage::storage_error)?;
                write_all!(tx);
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                    .await
                    .map_err(banto_storage::storage_error)?;
                // One writer at a time, taken before the first read (as in
                // `users.rs`): `before` is then the text this save replaces,
                // also when another save of the same key commits while this
                // one waits. A row lock would not cover a key that has no
                // row yet. Readers are not blocked.
                sqlx::query("LOCK TABLE message_overrides IN SHARE ROW EXCLUSIVE MODE")
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                write_all!(tx);
            }
        }
        Ok(changes)
    }

    /// Reset one text to the standard one (remove its row). `None` when
    /// there was no row (nothing to record). Works for a row whose key or
    /// locale the catalog no longer has - only the shapes are checked
    /// (`validation`, fields `locale` / `key`).
    pub async fn reset(
        &self,
        locale: &str,
        key: &str,
    ) -> Result<Option<MessageOverrideChange>, BantoError> {
        check_locale_shape(locale)?;
        if key.is_empty() || key.len() > MAX_KEY_LEN {
            return Err(BantoError::Validation {
                field_errors: vec![FieldError {
                    field: "key".to_string(),
                    message: "キーの形が正しくありません".to_string(),
                }],
            });
        }
        let dialect = self.db.dialect();
        // AssertSqlSafe: placeholders only.
        let sql = format!(
            "DELETE FROM message_overrides WHERE locale = {} AND key = {} RETURNING text",
            dialect.placeholder(1),
            dialect.placeholder(2),
        );
        let removed: Option<(String,)> = match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_as(sqlx::AssertSqlSafe(sql))
                    .bind(locale)
                    .bind(key)
                    .fetch_optional(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_as(sqlx::AssertSqlSafe(sql))
                    .bind(locale)
                    .bind(key)
                    .fetch_optional(pool)
                    .await
            }
        }
        .map_err(banto_storage::storage_error)?;
        Ok(removed.map(|(text,)| MessageOverrideChange {
            locale: locale.to_string(),
            key: key.to_string(),
            before: Some(text),
            after: None,
        }))
    }

    /// Reset every text of one locale (remove its rows, in one statement).
    /// Returns the removed rows sorted by key; empty when there were none.
    pub async fn reset_locale(
        &self,
        locale: &str,
    ) -> Result<Vec<MessageOverrideChange>, BantoError> {
        check_locale_shape(locale)?;
        // AssertSqlSafe: one placeholder only.
        let sql = format!(
            "DELETE FROM message_overrides WHERE locale = {} RETURNING key, text",
            self.db.dialect().placeholder(1),
        );
        let mut removed: Vec<(String, String)> = match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_as(sqlx::AssertSqlSafe(sql))
                    .bind(locale)
                    .fetch_all(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_as(sqlx::AssertSqlSafe(sql))
                    .bind(locale)
                    .fetch_all(pool)
                    .await
            }
        }
        .map_err(banto_storage::storage_error)?;
        removed.sort();
        Ok(removed
            .into_iter()
            .map(|(key, text)| MessageOverrideChange {
                locale: locale.to_string(),
                key,
                before: Some(text),
                after: None,
            })
            .collect())
    }
}

fn check_locale_shape(locale: &str) -> Result<(), BantoError> {
    if is_well_formed_locale(locale) {
        return Ok(());
    }
    Err(BantoError::Validation {
        field_errors: vec![FieldError {
            field: "locale".to_string(),
            message: MessageOverrideProblem::MalformedLocale.message(),
        }],
    })
}

/// The refusal of a save over [`MAX_SAVE_BYTES`]. Public for the REST route:
/// a body over the HTTP limit never reaches the service, and answers the same.
pub fn save_too_large_error() -> BantoError {
    entries_error("一度に保存する量が多すぎます。分けて保存してください".to_string())
}

fn entries_error(message: String) -> BantoError {
    BantoError::Validation {
        field_errors: vec![FieldError {
            field: "entries".to_string(),
            message,
        }],
    }
}

/// The most characters of a locale or a key echoed in a field error (they
/// are the caller's input, and a refused key can be any string).
const MAX_ECHO_CHARS: usize = 80;

fn echo(input: &str) -> String {
    if input.chars().count() <= MAX_ECHO_CHARS {
        return input.to_string();
    }
    let mut out: String = input.chars().take(MAX_ECHO_CHARS).collect();
    out.push('…');
    out
}

fn issues_error(issues: &[MessageOverrideIssue]) -> BantoError {
    let mut field_errors: Vec<FieldError> = issues
        .iter()
        .take(MAX_REPORTED_PROBLEMS)
        .map(|issue| FieldError {
            field: format!("{}/{}", echo(&issue.locale), echo(&issue.key)),
            message: issue.problem.message(),
        })
        .collect();
    if issues.len() > MAX_REPORTED_PROBLEMS {
        field_errors.push(FieldError {
            field: "entries".to_string(),
            message: format!(
                "ほかに{}件の文言に問題があります",
                issues.len() - MAX_REPORTED_PROBLEMS
            ),
        });
    }
    BantoError::Validation { field_errors }
}

#[cfg(test)]
mod tests;
