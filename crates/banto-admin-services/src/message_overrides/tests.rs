//! Tests of the message overrides service. The catalogs are small fixed
//! ones (no key of any app), and the table is re-stated here
//! (conventions §11): [`DDL`] MUST be kept in sync with
//! `apps/admin-template/core/migrations-sqlite/0018_message_overrides.sql`,
//! [`PG_DDL`] with the `migrations-postgres/` one.
//!
//! The PostgreSQL cases are under `pg_message_overrides` and are skipped
//! unless `BANTO_TEST_PG_URL` is set
//! (`cargo test -p banto-admin-services --features postgres pg_message_overrides`).

use super::*;

// The added languages (`languages.rs`).
mod languages;

pub(crate) const DDL: &str = "CREATE TABLE message_overrides (
    locale      TEXT NOT NULL,
    key         TEXT NOT NULL,
    text        TEXT NOT NULL,
    source_text TEXT NOT NULL,
    updated_by  TEXT NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (locale, key)
)";

#[cfg(feature = "postgres")]
const PG_DDL: &str = "CREATE TABLE message_overrides (
    locale      TEXT NOT NULL,
    key         TEXT NOT NULL,
    text        TEXT NOT NULL,
    source_text TEXT NOT NULL,
    updated_by  TEXT NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT (now()::text),
    PRIMARY KEY (locale, key)
)";

const EN: &str = r#"{
    "$schema": "https://inlang.com/schema/inlang-message-format",
    "greeting.hello": "Hello {name}",
    "greeting.plain": "Welcome",
    "list.range": "{from} to {to} of {total}",
    "editor.title": "Edit texts"
}"#;

const JA: &str = r#"{
    "$schema": "https://inlang.com/schema/inlang-message-format",
    "greeting.hello": "こんにちは、{name}さん",
    "greeting.plain": "ようこそ",
    "list.range": "{total}件中 {from}〜{to}",
    "editor.title": "文言の編集"
}"#;

fn catalog() -> MessageCatalog {
    MessageCatalog::from_json("en", &[("en", EN), ("ja", JA)]).unwrap()
}

async fn sqlite_db() -> Db {
    let db = Db::connect_sqlite_memory().await.unwrap();
    sqlx::query(DDL)
        .execute(db.as_sqlite().unwrap())
        .await
        .unwrap();
    db
}

fn service_on(db: &Db) -> MessageOverridesService {
    MessageOverridesService::new(db.clone(), catalog()).with_excluded_prefixes(["editor."])
}

async fn service() -> MessageOverridesService {
    service_on(&sqlite_db().await)
}

fn input(locale: &str, key: &str, text: &str) -> MessageOverrideInput {
    MessageOverrideInput {
        locale: locale.to_string(),
        key: key.to_string(),
        text: text.to_string(),
    }
}

fn field_errors(err: BantoError) -> Vec<(String, String)> {
    match err {
        BantoError::Validation { field_errors } => field_errors
            .into_iter()
            .map(|e| (e.field, e.message))
            .collect(),
        other => panic!("expected a validation error, got {other:?}"),
    }
}

fn problems(svc: &MessageOverridesService, entries: &[MessageOverrideInput]) -> Vec<&'static str> {
    svc.check(entries)
        .iter()
        .map(|issue| issue.problem.code())
        .collect()
}

// --- placeholders and the fingerprint ---------------------------------------

#[test]
fn placeholder_names_are_the_identifier_braces_only() {
    assert!(placeholder_names("Save").is_empty());
    assert_eq!(placeholder_names("Hello {name}"), ["name"]);
    // Without duplicates, sorted by code point (uppercase before lowercase,
    // `_` between them).
    assert_eq!(
        placeholder_names("{b} {a} {b} {_x} {Z}"),
        ["Z", "_x", "a", "b"]
    );
    // Not placeholders: spaces inside, a leading digit, an empty pair, an
    // unclosed brace, a non-ASCII name.
    assert!(placeholder_names("{ a } {1x} {} {open {名前}").is_empty());
    // The innermost pair of a doubled brace is one.
    assert_eq!(placeholder_names("{{inner}} {a}{b}"), ["a", "b", "inner"]);
    assert_eq!(placeholder_names("{a{b}"), ["b"]);
    assert_eq!(placeholder_names("日本語{count}件}"), ["count"]);
}

/// The value the screen's build must reproduce in JavaScript. The expected
/// hashes were computed outside this crate (Node's `crypto`) from the lines
/// in the comment below.
#[test]
fn the_fingerprint_of_a_fixed_catalog_is_fixed() {
    let entries = [
        ("$schema", "x"),
        ("b.two", "{count} of {total} ({count})"),
        ("a.one", "Save"),
        ("c.three", "{ not } {1x} {_ok} {{inner}}"),
        ("a.zeta", "Hello {name}"),
    ];
    // "a.one\t\na.zeta\tname\nb.two\tcount,total\nc.three\t_ok,inner\n"
    assert_eq!(
        catalog_fingerprint(entries),
        "81433a1dcc7b173c66c6a0817967d8cab16275bb1494825b58143324ec2a4dec"
    );
    // The order given does not matter.
    let mut reversed = entries;
    reversed.reverse();
    assert_eq!(catalog_fingerprint(reversed), catalog_fingerprint(entries));
    // No key: the SHA-256 of nothing.
    assert_eq!(
        catalog_fingerprint([("$schema", "x")]),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn the_fingerprint_follows_keys_and_placeholders_but_not_the_wording() {
    let base = catalog_fingerprint([("a", "Hello {name}"), ("b", "Bye")]);
    assert_eq!(
        base,
        catalog_fingerprint([("a", "Good morning, {name}!"), ("b", "See you")])
    );
    assert_ne!(
        base,
        catalog_fingerprint([("a", "Hello {user}"), ("b", "Bye")])
    );
    assert_ne!(base, catalog_fingerprint([("a", "Hello {name}")]));
    assert_ne!(
        base,
        catalog_fingerprint([("a", "Hello {name}"), ("c", "Bye")])
    );
}

#[test]
fn the_catalog_takes_its_fingerprint_from_the_base_locale() {
    let catalog = catalog();
    assert_eq!(catalog.base_locale(), "en");
    assert_eq!(catalog.locales(), ["en", "ja"]);
    let parsed: Map<String, Value> = serde_json::from_str(EN).unwrap();
    assert_eq!(
        catalog.fingerprint(),
        catalog_fingerprint(
            parsed
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str().unwrap()))
        )
    );
    assert!(!catalog.contains_key("$schema"));
    assert_eq!(
        catalog.keys().collect::<Vec<_>>(),
        [
            "editor.title",
            "greeting.hello",
            "greeting.plain",
            "list.range"
        ]
    );
    assert_eq!(
        catalog.standard_text("ja", "greeting.plain"),
        Some("ようこそ")
    );
    // A locale without a catalog reads the base locale's text.
    assert_eq!(
        catalog.standard_text("fr", "greeting.plain"),
        Some("Welcome")
    );
    assert_eq!(catalog.standard_text("en", "nope"), None);
    assert_eq!(
        catalog.placeholders("list.range").unwrap(),
        ["from", "to", "total"]
    );
    assert!(catalog.inconsistencies().is_empty());
}

#[test]
fn a_catalog_that_cannot_be_used_is_an_error() {
    let bad = |base: &str, sources: &[(&str, &str)]| {
        MessageCatalog::from_json(base, sources)
            .unwrap_err()
            .to_string()
    };
    assert!(bad("en", &[("en", "not json")]).contains("message catalog"));
    assert!(bad("en", &[("en", "[]")]).contains("message catalog"));
    assert!(bad("en", &[("en", r#"{"a\tb": "x"}"#)]).contains("control character"));
    assert!(bad("en", &[("ja", "{}")]).contains("base locale"));
    assert!(bad("en", &[("en", "{}"), ("en", "{}")]).contains("twice"));
    assert!(bad("en", &[("e", "{}")]).contains("malformed"));
}

#[test]
fn inconsistencies_name_the_locale_and_the_key() {
    let catalog = MessageCatalog::from_json(
        "en",
        &[
            ("en", r#"{"a": "Hello {name}", "b": "Bye"}"#),
            ("ja", r#"{"a": "こんにちは {user}", "c": "余分"}"#),
        ],
    )
    .unwrap();
    assert_eq!(
        catalog.inconsistencies(),
        [
            "ja: a: placeholders {user} but the base locale has {name}",
            "ja: b: missing",
            "ja: c: not in the base locale",
        ]
    );
}

#[test]
fn locales_are_checked_by_shape_only() {
    for ok in [
        "en",
        "ja",
        "pt-BR",
        "zh-Hant-TW",
        "de-1996",
        "fil",
        "x1".repeat(0).as_str(),
    ]
    .into_iter()
    .filter(|l| !l.is_empty())
    {
        assert!(is_well_formed_locale(ok), "{ok}");
    }
    for bad in [
        "",
        "e",
        "e1",
        "en_US",
        "en-",
        "-en",
        "en--US",
        "日本語",
        "en US",
        "en/../x",
        "abcdefghi",
        "en-abcdefghi",
        "aa-bbbbbbbb-cccccccc-dddddddd-eeeeeeee-f",
    ] {
        assert!(!is_well_formed_locale(bad), "{bad:?}");
    }
}

// --- save: the checks ---------------------------------------------------------

#[tokio::test]
async fn each_problem_is_found_and_named() {
    let svc = service().await;
    let long = "あ".repeat(MAX_OVERRIDE_TEXT_CHARS + 1);
    let cases = [
        (input("e", "greeting.plain", "x"), "malformed_locale"),
        (input("fr", "greeting.plain", "x"), "locale_not_accepted"),
        (input("ja", "greeting.nope", "x"), "unknown_key"),
        (input("ja", "$schema", "x"), "unknown_key"),
        (input("ja", "editor.title", "x"), "excluded_key"),
        (input("ja", "greeting.plain", ""), "empty_text"),
        (input("ja", "greeting.plain", " \n\t"), "empty_text"),
        (input("ja", "greeting.plain", &long), "text_too_long"),
        (input("ja", "greeting.plain", "a\0b"), "invalid_character"),
        (
            input("ja", "greeting.hello", "やあ"),
            "placeholder_mismatch",
        ),
        (
            input("ja", "greeting.plain", "やあ {name}"),
            "placeholder_mismatch",
        ),
        (
            input("ja", "greeting.hello", "やあ {user}"),
            "placeholder_mismatch",
        ),
    ];
    for (entry, code) in &cases {
        assert_eq!(
            problems(&svc, std::slice::from_ref(entry)),
            [*code],
            "{entry:?}"
        );
        assert!(svc
            .save(std::slice::from_ref(entry), "alice")
            .await
            .is_err());
    }
    assert!(
        svc.list().await.unwrap().rows.is_empty(),
        "nothing was written"
    );

    // Exactly at the limit, and placeholders in another order or repeated.
    let at_limit = "あ".repeat(MAX_OVERRIDE_TEXT_CHARS);
    let fine = [
        input("ja", "greeting.plain", &at_limit),
        input("en", "list.range", "{total}: {to}..{from} ({total})"),
        input("ja", "greeting.hello", "{name} さん { こんにちは }"),
    ];
    assert!(problems(&svc, &fine).is_empty());
    assert_eq!(svc.save(&fine, "alice").await.unwrap().len(), 3);
}

#[tokio::test]
async fn a_placeholder_mismatch_says_which_names() {
    let svc = service().await;
    let issues = svc.check(&[input("ja", "list.range", "{from} {page}")]);
    assert_eq!(
        issues[0].problem,
        MessageOverrideProblem::PlaceholderMismatch {
            missing: vec!["to".to_string(), "total".to_string()],
            extra: vec!["page".to_string()],
        }
    );
    let errors = field_errors(
        svc.save(&[input("ja", "list.range", "{from} {page}")], "alice")
            .await
            .unwrap_err(),
    );
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].0, "ja/list.range");
    assert!(errors[0].1.contains("{to} {total}"), "{}", errors[0].1);
    assert!(errors[0].1.contains("{page}"), "{}", errors[0].1);
}

#[tokio::test]
async fn a_save_is_all_or_nothing_and_names_every_refused_entry() {
    let svc = service().await;
    svc.save(&[input("ja", "greeting.plain", "前の値")], "alice")
        .await
        .unwrap();

    let errors = field_errors(
        svc.save(
            &[
                input("ja", "greeting.plain", "新しい値"),
                input("ja", "greeting.nope", "x"),
                input("en", "greeting.hello", "Hi {name}"),
                input("en", "greeting.hello", "Hey {name}"),
                input("xx", "greeting.plain", "x"),
            ],
            "bob",
        )
        .await
        .unwrap_err(),
    );
    assert_eq!(
        errors
            .iter()
            .map(|(field, _)| field.as_str())
            .collect::<Vec<_>>(),
        ["ja/greeting.nope", "en/greeting.hello", "xx/greeting.plain"]
    );
    assert!(
        errors[1].1.contains("2 回"),
        "the second of a pair is the duplicate"
    );

    let rows = svc.list().await.unwrap().rows;
    assert_eq!(
        rows.len(),
        1,
        "the good entries of a refused save are not written"
    );
    assert_eq!(rows[0].text, "前の値");
    assert_eq!(rows[0].updated_by, "alice");
}

#[tokio::test]
async fn the_size_of_a_save_is_bounded() {
    let svc = service().await;
    let errors = field_errors(svc.save(&[], "alice").await.unwrap_err());
    assert_eq!(errors[0].0, "entries");

    let too_many = vec![input("ja", "greeting.plain", "x"); MAX_OVERRIDES_PER_SAVE + 1];
    let errors = field_errors(svc.save(&too_many, "alice").await.unwrap_err());
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].0, "entries");
    assert!(errors[0].1.contains(&MAX_OVERRIDES_PER_SAVE.to_string()));
}

#[tokio::test]
async fn a_save_is_bounded_in_bytes_as_well_as_in_entries() {
    let svc = service().await;
    let entry = input(
        "ja",
        "greeting.plain",
        &"あ".repeat(MAX_OVERRIDE_TEXT_CHARS),
    );
    let each = serde_json::to_vec(&entry).unwrap().len() + 1; // and its comma
    let fits = MAX_SAVE_BYTES / each - 1;
    assert!(fits + 2 < MAX_OVERRIDES_PER_SAVE);

    // Under the limit the entries themselves are looked at (the repeats here).
    let errors = field_errors(
        svc.save(&vec![entry.clone(); fits], "alice")
            .await
            .unwrap_err(),
    );
    assert_eq!(errors[0].0, "ja/greeting.plain");
    // Over it the save is refused as a whole.
    let errors = field_errors(svc.save(&vec![entry; fits + 2], "alice").await.unwrap_err());
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].0, "entries");
}

#[tokio::test]
async fn a_refused_save_lists_a_bounded_number_of_problems() {
    let svc = service().await;
    let many: Vec<_> = (0..MAX_REPORTED_PROBLEMS + 7)
        .map(|n| input("ja", &format!("nope.{n}"), "x"))
        .collect();
    let errors = field_errors(svc.save(&many, "alice").await.unwrap_err());
    assert_eq!(errors.len(), MAX_REPORTED_PROBLEMS + 1);
    assert_eq!(errors[0].0, "ja/nope.0");
    let last = errors.last().unwrap();
    assert_eq!(last.0, "entries");
    assert!(last.1.contains('7'), "{}", last.1);

    // A refused key is the caller's input: echoed, but cut.
    let errors = field_errors(
        svc.save(&[input("ja", &"k".repeat(5_000), "x")], "alice")
            .await
            .unwrap_err(),
    );
    assert!(errors[0].0.chars().count() < 100);
    assert!(errors[0].0.ends_with('…'));
}

#[tokio::test]
async fn accepted_locales_come_from_the_wiring() {
    let db = sqlite_db().await;
    let listed = service_on(&db);
    assert_eq!(
        problems(&listed, &[input("fr", "greeting.plain", "Bienvenue")]),
        ["locale_not_accepted"]
    );

    let only_ja =
        service_on(&db).with_accepted_locales(AcceptedLocales::Listed(vec!["ja".to_string()]));
    assert_eq!(
        problems(&only_ja, &[input("en", "greeting.plain", "Hi")]),
        ["locale_not_accepted"]
    );

    let any = service_on(&db).with_accepted_locales(AcceptedLocales::AnyWellFormed);
    assert_eq!(
        problems(&any, &[input("f", "greeting.plain", "x")]),
        ["malformed_locale"]
    );
    any.save(&[input("fr", "greeting.plain", "Bienvenue")], "alice")
        .await
        .unwrap();
    let row = &any.list().await.unwrap().rows[0];
    // A locale without a catalog is measured against the base locale's text.
    assert_eq!(row.source_text, "Welcome");
    assert_eq!(row.status, MessageOverrideStatus::Active);
    // Serving does not depend on what may be SAVED now.
    assert_eq!(
        listed.delivery().await.unwrap().overrides["fr"]["greeting.plain"],
        "Bienvenue"
    );
}

// --- save, list, delivery, reset ---------------------------------------------

/// The round trip, written once and run on both backends.
async fn round_trip(svc: &MessageOverridesService) {
    assert_eq!(
        svc.delivery().await.unwrap(),
        MessageOverridesDelivery {
            fingerprint: catalog().fingerprint().to_string(),
            overrides: BTreeMap::new(),
        }
    );

    let changes = svc
        .save(
            &[
                input("ja", "greeting.hello", "{name}さん、お疲れさまです"),
                input("en", "greeting.plain", "Hi there"),
            ],
            "alice",
        )
        .await
        .unwrap();
    assert_eq!(
        changes,
        [
            MessageOverrideChange {
                locale: "ja".to_string(),
                key: "greeting.hello".to_string(),
                before: None,
                after: Some("{name}さん、お疲れさまです".to_string()),
            },
            MessageOverrideChange {
                locale: "en".to_string(),
                key: "greeting.plain".to_string(),
                before: None,
                after: Some("Hi there".to_string()),
            },
        ]
    );

    // A second save replaces the row and reports the text before.
    let changes = svc
        .save(&[input("en", "greeting.plain", "Hello there")], "bob")
        .await
        .unwrap();
    assert_eq!(changes[0].before.as_deref(), Some("Hi there"));

    let list = svc.list().await.unwrap();
    assert_eq!(list.fingerprint, catalog().fingerprint());
    assert_eq!(list.rows.len(), 2);
    let (en, ja) = (&list.rows[0], &list.rows[1]);
    assert_eq!(
        (en.locale.as_str(), en.key.as_str(), en.text.as_str()),
        ("en", "greeting.plain", "Hello there")
    );
    assert_eq!(en.source_text, "Welcome");
    assert_eq!(en.standard_text.as_deref(), Some("Welcome"));
    assert_eq!(en.status, MessageOverrideStatus::Active);
    assert_eq!(en.updated_by, "bob");
    assert!(!en.updated_at.is_empty());
    assert_eq!(ja.source_text, "こんにちは、{name}さん");
    assert_eq!(ja.updated_by, "alice");

    let delivery = svc.delivery().await.unwrap();
    assert_eq!(delivery.overrides.len(), 2);
    assert_eq!(delivery.overrides["en"]["greeting.plain"], "Hello there");
    assert_eq!(
        delivery.overrides["ja"]["greeting.hello"],
        "{name}さん、お疲れさまです"
    );

    // Reset one: the row is gone, the answer says what it held.
    assert_eq!(
        svc.reset("en", "greeting.plain").await.unwrap(),
        Some(MessageOverrideChange {
            locale: "en".to_string(),
            key: "greeting.plain".to_string(),
            before: Some("Hello there".to_string()),
            after: None,
        })
    );
    assert_eq!(svc.reset("en", "greeting.plain").await.unwrap(), None);
    assert!(!svc.delivery().await.unwrap().overrides.contains_key("en"));

    // Reset a locale: only that locale's rows, sorted by key.
    svc.save(
        &[
            input("ja", "list.range", "{from}-{to}/{total}"),
            input("en", "greeting.hello", "Hi {name}"),
        ],
        "alice",
    )
    .await
    .unwrap();
    let removed = svc.reset_locale("ja").await.unwrap();
    assert_eq!(
        removed.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(),
        ["greeting.hello", "list.range"]
    );
    assert!(removed
        .iter()
        .all(|c| c.after.is_none() && c.before.is_some()));
    assert!(svc.reset_locale("ja").await.unwrap().is_empty());
    let left = svc.list().await.unwrap().rows;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].locale, "en");
}

/// `save_if_unchanged`: one text that is not what was shown any more refuses
/// the whole save; rows the save does not name do not matter.
async fn a_save_of_shown_texts(svc: &MessageOverridesService) {
    svc.reset_locale("ja").await.unwrap();
    svc.reset_locale("en").await.unwrap();
    svc.save(&[input("en", "greeting.plain", "shown")], "alice")
        .await
        .unwrap();
    let shown = svc.list().await.unwrap().rows[0].revision.clone();
    let entries = [
        input("ja", "greeting.plain", "新しい"),
        input("en", "greeting.plain", "new"),
    ];
    let save = |replaces: Vec<Option<String>>| async move {
        svc.save_if_unchanged(
            &[
                input("ja", "greeting.plain", "新しい"),
                input("en", "greeting.plain", "new"),
            ],
            Some(&replaces),
            "alice",
        )
        .await
    };
    let texts = || async {
        let rows = svc.list().await.unwrap().rows;
        rows.into_iter()
            .map(|row| (row.locale, row.text))
            .collect::<Vec<_>>()
    };
    let pair = |locale: &str, text: &str| (locale.to_string(), text.to_string());

    // Changed since: the first entry, which is as shown, is not kept either.
    svc.save(&[input("en", "greeting.plain", "another's")], "bob")
        .await
        .unwrap();
    let refused = save(vec![None, Some(shown.clone())]).await;
    assert!(matches!(refused, Err(BantoError::Conflict { .. })));
    assert_eq!(texts().await, [pair("en", "another's")]);

    // Removed since, and: a row where there was none.
    svc.reset("en", "greeting.plain").await.unwrap();
    let refused = save(vec![None, Some(shown.clone())]).await;
    assert!(matches!(refused, Err(BantoError::Conflict { .. })));
    svc.save(
        &[
            input("ja", "greeting.plain", "別の人"),
            input("en", "greeting.plain", "shown"),
        ],
        "bob",
    )
    .await
    .unwrap();
    let refused = save(vec![None, Some(shown.clone())]).await;
    assert!(matches!(refused, Err(BantoError::Conflict { .. })));
    assert_eq!(texts().await, [pair("en", "shown"), pair("ja", "別の人")]);

    // As shown: saved, whatever happened to other rows.
    svc.reset("ja", "greeting.plain").await.unwrap();
    svc.save(&[input("ja", "greeting.hello", "{name}")], "bob")
        .await
        .unwrap();
    assert_eq!(save(vec![None, Some(shown)]).await.unwrap().len(), 2);
    assert_eq!(
        texts().await,
        [
            pair("en", "new"),
            pair("ja", "{name}"),
            pair("ja", "新しい")
        ]
    );

    let errors = field_errors(
        svc.save_if_unchanged(&entries, Some(&[None]), "alice")
            .await
            .unwrap_err(),
    );
    assert_eq!(errors[0].0, "replaces");
}

#[tokio::test]
async fn save_list_delivery_and_reset_on_sqlite() {
    let svc = service().await;
    round_trip(&svc).await;
    a_save_of_shown_texts(&svc).await;
}

#[cfg(feature = "postgres")]
mod pg_message_overrides {
    use super::*;

    /// Another writer holds an uncommitted text of the same key while a save
    /// starts: the save waits, and the `before` it returns (the audit row's)
    /// is the text that writer committed - for a key that had a row, and for
    /// one that had none.
    async fn a_waiting_save_reports_the_text_it_replaced(svc: &MessageOverridesService, db: &Db) {
        let pool = db.as_postgres().unwrap();
        svc.save(&[input("ja", "greeting.plain", "A")], "alice")
            .await
            .unwrap();
        svc.reset("en", "greeting.plain").await.unwrap();

        for locale in ["ja", "en"] {
            let mut other = pool.begin().await.unwrap();
            let other_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
                .fetch_one(&mut *other)
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO message_overrides (locale, key, text, source_text, updated_by) \
                 VALUES ($1, 'greeting.plain', 'B', '', 'bob') \
                 ON CONFLICT (locale, key) DO UPDATE SET text = excluded.text",
            )
            .bind(locale)
            .execute(&mut *other)
            .await
            .unwrap();

            let waiting_save = tokio::spawn({
                let svc = svc.clone();
                async move {
                    svc.save(&[input(locale, "greeting.plain", "C")], "carol")
                        .await
                }
            });
            // Commit only once the save waits on THIS connection's lock.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_stat_activity WHERE $1 = ANY(pg_blocking_pids(pid))",
                )
                .bind(other_pid)
                .fetch_one(pool)
                .await
                .unwrap();
                if waiting > 0 {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "the save never waited for the other writer"
                );
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            other.commit().await.unwrap();

            let changes = waiting_save.await.unwrap().unwrap();
            assert_eq!(changes[0].before.as_deref(), Some("B"), "{locale}");
            assert_eq!(changes[0].after.as_deref(), Some("C"), "{locale}");
        }
    }

    #[tokio::test]
    async fn save_list_delivery_and_reset_on_postgres() {
        let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
            return;
        };
        // A schema of its own (the pattern of `config_drafts`' `pg_bench`).
        let schema = format!("banto_1266_{}", std::process::id());
        let admin = Db::connect_postgres(&url).await.unwrap();
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(admin.as_postgres().unwrap())
                .await
                .unwrap();
        }
        let sep = if url.contains('?') { '&' } else { '?' };
        let scoped = format!("{url}{sep}options=-c%20search_path%3D{schema}");
        let db = Db::connect_postgres(&scoped).await.unwrap();
        sqlx::query(PG_DDL)
            .execute(db.as_postgres().unwrap())
            .await
            .unwrap();

        let svc = service_on(&db);
        round_trip(&svc).await;
        // All or nothing on this backend too.
        assert!(svc
            .save(
                &[
                    input("ja", "greeting.plain", "書かれない"),
                    input("ja", "greeting.nope", "x"),
                ],
                "alice",
            )
            .await
            .is_err());
        assert!(!svc.delivery().await.unwrap().overrides.contains_key("ja"));

        a_waiting_save_reports_the_text_it_replaced(&svc, &db).await;
        a_save_of_shown_texts(&svc).await;

        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP SCHEMA IF EXISTS {schema} CASCADE"
        )))
        .execute(admin.as_postgres().unwrap())
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn reset_checks_shapes_only_so_stale_rows_can_be_removed() {
    let db = sqlite_db().await;
    let svc = service_on(&db).with_accepted_locales(AcceptedLocales::AnyWellFormed);
    svc.save(&[input("fr", "greeting.plain", "Bienvenue")], "alice")
        .await
        .unwrap();
    // The app no longer accepts `fr` and no longer has the key.
    let later = MessageOverridesService::new(
        db.clone(),
        MessageCatalog::from_json("en", &[("en", r#"{"other": "x"}"#)]).unwrap(),
    );
    assert!(later.reset("fr", "greeting.plain").await.unwrap().is_some());

    for (locale, key, field) in [
        ("f", "greeting.plain", "locale"),
        ("fr", "", "key"),
        ("fr", &"k".repeat(MAX_KEY_LEN + 1) as &str, "key"),
    ] {
        let errors = field_errors(later.reset(locale, key).await.unwrap_err());
        assert_eq!(errors[0].0, field);
    }
    let errors = field_errors(later.reset_locale("not a locale").await.unwrap_err());
    assert_eq!(errors[0].0, "locale");
}

/// ADR-0044 decision 8: an update of the app never deletes rows; what no
/// longer fits is kept, shown with its state, and not served.
#[tokio::test]
async fn rows_that_no_longer_fit_are_kept_but_not_served() {
    let db = sqlite_db().await;
    let before = MessageOverridesService::new(db.clone(), catalog());
    before
        .save(
            &[
                input("ja", "greeting.hello", "やあ、{name}"),
                input("ja", "greeting.plain", "いらっしゃいませ"),
                input("ja", "list.range", "{from}-{to}/{total}"),
                input("ja", "editor.title", "用語の編集"),
                input("en", "greeting.plain", "Hi"),
            ],
            "alice",
        )
        .await
        .unwrap();

    // The next version of the app: `greeting.hello` takes another
    // placeholder, `greeting.plain` was reworded in Japanese, `list.range`
    // is gone, and `editor.` became excluded.
    let next = MessageCatalog::from_json(
        "en",
        &[
            (
                "en",
                r#"{"greeting.hello": "Hello {user}", "greeting.plain": "Welcome", "editor.title": "Edit texts"}"#,
            ),
            (
                "ja",
                r#"{"greeting.hello": "こんにちは、{user}さん", "greeting.plain": "ようこそ！", "editor.title": "文言の編集"}"#,
            ),
        ],
    )
    .unwrap();
    assert_ne!(next.fingerprint(), catalog().fingerprint());
    let after =
        MessageOverridesService::new(db.clone(), next.clone()).with_excluded_prefixes(["editor."]);

    let list = after.list().await.unwrap();
    assert_eq!(list.fingerprint, next.fingerprint());
    let states: Vec<_> = list
        .rows
        .iter()
        .map(|row| (row.locale.as_str(), row.key.as_str(), row.status))
        .collect();
    use MessageOverrideStatus as S;
    assert_eq!(
        states,
        [
            ("en", "greeting.plain", S::Active),
            ("ja", "editor.title", S::Excluded),
            ("ja", "greeting.hello", S::PlaceholderMismatch),
            ("ja", "greeting.plain", S::SourceChanged),
            ("ja", "list.range", S::MissingKey),
        ]
    );
    let gone = &list.rows[4];
    assert_eq!(gone.standard_text, None);
    assert_eq!(gone.source_text, "{total}件中 {from}〜{to}");
    let reworded = &list.rows[3];
    assert_eq!(reworded.source_text, "ようこそ");
    assert_eq!(reworded.standard_text.as_deref(), Some("ようこそ！"));

    let delivery = after.delivery().await.unwrap();
    assert_eq!(delivery.fingerprint, next.fingerprint());
    assert_eq!(
        serde_json::to_value(&delivery.overrides).unwrap(),
        json!({
            "en": { "greeting.plain": "Hi" },
            "ja": { "greeting.plain": "いらっしゃいませ" },
        })
    );

    // Saving the text again (the admin looked at it) makes it current.
    after
        .save(&[input("ja", "greeting.plain", "いらっしゃいませ")], "bob")
        .await
        .unwrap();
    let row = after
        .list()
        .await
        .unwrap()
        .rows
        .into_iter()
        .find(|row| row.key == "greeting.plain" && row.locale == "ja")
        .unwrap();
    assert_eq!(row.status, S::Active);
    assert_eq!(row.source_text, "ようこそ！");
}

#[test]
fn the_wire_names_are_camel_case() {
    let row = MessageOverrideRow {
        locale: "ja".to_string(),
        key: "k".to_string(),
        text: "t".to_string(),
        revision: "r".to_string(),
        source_text: "s".to_string(),
        standard_text: None,
        status: MessageOverrideStatus::PlaceholderMismatch,
        updated_at: "2026-01-01 00:00:00".to_string(),
        updated_by: "alice".to_string(),
    };
    assert_eq!(
        serde_json::to_value(&row).unwrap(),
        json!({
            "locale": "ja", "key": "k", "text": "t", "revision": "r", "sourceText": "s",
            "standardText": null, "status": "placeholderMismatch",
            "updatedAt": "2026-01-01 00:00:00", "updatedBy": "alice",
        })
    );
    for (status, word) in [
        (MessageOverrideStatus::Active, "active"),
        (MessageOverrideStatus::SourceChanged, "sourceChanged"),
        (MessageOverrideStatus::MissingKey, "missingKey"),
        (MessageOverrideStatus::Excluded, "excluded"),
    ] {
        assert_eq!(serde_json::to_value(status).unwrap(), json!(word));
    }
    assert!(serde_json::from_value::<MessageOverrideInput>(
        json!({ "locale": "ja", "key": "k", "text": "t", "sourceText": "x" })
    )
    .is_err());
}

// --- the audit detail ------------------------------------------------------------

fn change(
    locale: &str,
    key: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> MessageOverrideChange {
    MessageOverrideChange {
        locale: locale.to_string(),
        key: key.to_string(),
        before: before.map(str::to_string),
        after: after.map(str::to_string),
    }
}

#[test]
fn the_audit_detail_lists_locale_key_and_both_texts() {
    let detail = message_overrides_audit_detail(&[
        change("ja", "greeting.plain", None, Some("いらっしゃいませ")),
        change("en", "a/b~c", Some("old"), Some("new")),
        change("en", "gone", Some("was"), None),
        // Re-stated: counted, but no entry.
        change("en", "same", Some("x"), Some("x")),
    ]);
    assert_eq!(
        detail,
        json!({
            "count": 4,
            "changes": [
                { "field": "/en/a~1b~0c", "before": "old", "after": "new" },
                { "field": "/en/gone", "before": "was", "after": null },
                { "field": "/ja/greeting.plain", "before": null, "after": "いらっしゃいませ" },
            ],
        })
    );
}

#[test]
fn the_audit_detail_of_a_big_write_stays_small() {
    let long = "あ".repeat(MAX_OVERRIDE_TEXT_CHARS);
    let changes: Vec<_> = (0..MAX_OVERRIDES_PER_SAVE)
        .map(|n| change("ja", &format!("key.{n:05}"), None, Some(&long)))
        .collect();
    let detail = message_overrides_audit_detail(&changes);
    assert_eq!(detail["count"], MAX_OVERRIDES_PER_SAVE);
    assert_eq!(detail["changesTruncated"], true);
    let listed = detail["changes"].as_array().unwrap();
    assert!(!listed.is_empty() && listed.len() <= crate::audit::diff::MAX_PATH_CHANGES);
    assert!(detail.to_string().len() < 40 * 1024);
    // Each text is cut.
    let after = listed[0]["after"].as_str().unwrap();
    assert!(after.chars().count() <= crate::audit::diff::MAX_VALUE_CHARS + 1);

    // A whole locale reset is one entry per text, not one for the locale.
    let reset = message_overrides_audit_detail(&[
        change("ja", "a", Some("1"), None),
        change("ja", "b", Some("2"), None),
    ]);
    assert_eq!(reset["changes"].as_array().unwrap().len(), 2);
    assert!(reset.get("changesTruncated").is_none());
}

/// A message with variants (plurals) is an array in the inlang format. An app
/// that has one must still start; the key just cannot be overridden, and it
/// is not part of the fingerprint.
#[test]
fn a_message_that_is_not_a_string_is_left_out_of_the_catalog() {
    let plain = r#"{"a": "A {name}"}"#;
    let with_variants = r#"{"a": "A {name}", "b": [{"match": {"count=one": "1"}}]}"#;
    let catalog = MessageCatalog::from_json("en", &[("en", with_variants)]).unwrap();
    assert!(catalog.contains_key("a"));
    assert!(!catalog.contains_key("b"));
    assert_eq!(
        catalog.fingerprint(),
        MessageCatalog::from_json("en", &[("en", plain)])
            .unwrap()
            .fingerprint()
    );
}
