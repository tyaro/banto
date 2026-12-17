//! Tests of the added languages (`message_overrides/languages.rs`). The
//! table is re-stated here (conventions §11): [`LANGUAGES_DDL`] MUST be kept
//! in sync with
//! `apps/admin-template/core/migrations-sqlite/0019_message_languages.sql`,
//! [`PG_LANGUAGES_DDL`] with the `migrations-postgres/` one.
//!
//! The PostgreSQL cases are under `pg_message_overrides` (the same filter as
//! the parent's) and are skipped unless `BANTO_TEST_PG_URL` is set.

use super::*;

const LANGUAGES_DDL: &str = "CREATE TABLE message_languages (
    code            TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    fallback_locale TEXT NOT NULL,
    published       INTEGER NOT NULL DEFAULT 0,
    revision        TEXT NOT NULL,
    updated_by      TEXT NOT NULL,
    updated_at      TEXT NOT NULL DEFAULT (datetime('now'))
)";

#[cfg(feature = "postgres")]
const PG_LANGUAGES_DDL: &str = "CREATE TABLE message_languages (
    code            TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    fallback_locale TEXT NOT NULL,
    published       BOOLEAN NOT NULL DEFAULT FALSE,
    revision        TEXT NOT NULL,
    updated_by      TEXT NOT NULL,
    updated_at      TEXT NOT NULL DEFAULT (now()::text)
)";

async fn sqlite_db_with_languages() -> Db {
    let db = sqlite_db().await;
    sqlx::query(LANGUAGES_DDL)
        .execute(db.as_sqlite().unwrap())
        .await
        .unwrap();
    db
}

fn languages_on(db: &Db) -> MessageOverridesService {
    service_on(db).with_languages()
}

async fn languages_service() -> MessageOverridesService {
    languages_on(&sqlite_db_with_languages().await)
}

fn settings(name: &str, fallback: &str, published: bool) -> MessageLanguageSettings {
    MessageLanguageSettings {
        name: name.to_string(),
        fallback_locale: fallback.to_string(),
        published,
    }
}

/// The revision the admin's list shows for `code`.
async fn revision_of(svc: &MessageOverridesService, code: &str) -> String {
    let list = svc.list_languages().await.unwrap();
    let row = list.into_iter().find(|row| row.language.code == code);
    row.expect("the language").language.revision
}

/// What recognises the stored texts of a language, as the row list says now
/// (`""` when it has none).
async fn texts_of(svc: &MessageOverridesService, code: &str) -> String {
    let list = svc.list().await.unwrap();
    list.texts_revisions.get(code).cloned().unwrap_or_default()
}

fn language_problem(code: &str) -> &'static str {
    canonical_language_code(code).unwrap_err().code()
}

/// Insert a text without the service's checks.
async fn raw_text(db: &Db, locale: &str, key: &str, text: &str) {
    let sql = format!(
        "INSERT INTO message_overrides (locale, key, text, source_text, updated_by) \
         VALUES ({}, '', 'raw')",
        db.dialect().placeholders(3)
    );
    match db {
        Db::Sqlite(pool) => {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(locale)
                .bind(key)
                .bind(text)
                .execute(pool)
                .await
                .unwrap();
        }
        #[cfg(feature = "postgres")]
        Db::Postgres(pool) => {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(locale)
                .bind(key)
                .bind(text)
                .execute(pool)
                .await
                .unwrap();
        }
    }
}

// --- the code ----------------------------------------------------------------

#[test]
fn a_code_is_language_script_region_and_nothing_else() {
    for (given, canonical) in [
        ("fr", "fr"),
        ("FR", "fr"),
        ("fil", "fil"),
        ("zh-hans", "zh-Hans"),
        ("ZH-HANT-tw", "zh-Hant-TW"),
        ("pt-br", "pt-BR"),
        ("es-419", "es-419"),
        ("sr-Latn-RS", "sr-Latn-RS"),
    ] {
        assert_eq!(
            canonical_language_code(given).as_deref(),
            Ok(canonical),
            "{given}"
        );
    }
    for malformed in [
        "",
        "f",
        "fren",
        "f1",
        "fr-",
        "-fr",
        "fr--FR",
        "fr_FR",
        " fr",
        "fr ",
        "fr-F",
        "fr-FRA",
        "fr-41",
        "fr-4190",
        "fr-FR-Latn",
        "fr-Latn-Latn",
        "fr-FR-BE",
        "de-1996",
        "de-DE-1996",
        "ca-valencia",
        "en-u-ca-gregory",
        "en-x-private",
        "x-private",
        "zh-Hans-CN-x-a",
        "ｆｒ",
        "fr\n",
        // Codes that name no language.
        "und",
        "UND-Latn",
        "mul",
        "mis",
        "zxx",
    ] {
        assert_eq!(
            language_problem(malformed),
            "malformed_code",
            "{malformed:?}"
        );
    }
}

#[test]
fn a_right_to_left_language_is_refused_by_script_then_by_language() {
    // By the language (its likely script), 2- and 3-letter codes.
    for code in [
        "ar", "he", "iw", "fa", "ur", "ps", "sd", "ug", "yi", "ji", "dv", "ckb", "ks", "syr",
        "arc", "nqo", "AR", "ar-EG", "fa-AF", "he-IL", "ara", "heb", "urd",
    ] {
        assert_eq!(language_problem(code), "right_to_left", "{code}");
    }
    // By the script, whatever the language.
    for code in [
        "ku-Arab",
        "az-arab",
        "ff-Adlm",
        "pa-Arab-PK",
        "man-Nkoo",
        "en-Hebr",
        "uz-Arab",
        "ms-Arab",
        "fr-Syrc",
        "fr-Thaa",
        "rhg-Rohg",
        "fr-Mand",
        "fr-Samr",
    ] {
        assert_eq!(language_problem(code), "right_to_left", "{code}");
    }
    // By the region, where it decides the likely script.
    for code in ["az-IR", "ku-IQ", "pa-PK", "uz-AF", "kk-CN"] {
        assert_eq!(language_problem(code), "right_to_left", "{code}");
    }
    // Written left to right: by default, or because the script says so.
    for code in [
        "az", "ku", "ku-Latn", "ku-TR", "pa", "uz", "ms", "ff", "tr", "id", "ha", "sw", "kk", "ky",
        "tg", "ar-Latn", "fa-Cyrl", "ks-Deva", "sd-Deva", "sd-IN", "ug-Cyrl", "yi-Latn",
    ] {
        assert!(canonical_language_code(code).is_ok(), "{code}");
    }
}

#[test]
fn the_lists_of_right_to_left_languages_are_sorted() {
    // `binary_search` needs it.
    use crate::message_overrides::languages as rules;
    let all = [
        rules::RTL_LANGUAGES,
        rules::RTL_BY_REGION,
        rules::LTR_BY_REGION,
    ];
    for list in all {
        assert!(list.windows(2).all(|pair| pair[0] < pair[1]));
    }
}

// --- adding ------------------------------------------------------------------

#[tokio::test]
async fn an_added_language_is_checked() {
    let svc = languages_service().await;
    let refused = |err: BantoError| field_errors(err);

    // A catalog locale, in any case.
    for code in ["ja", "EN"] {
        let err = svc
            .add_language(code, "x", "en", "alice")
            .await
            .unwrap_err();
        assert_eq!(
            refused(err),
            [(
                "code".to_string(),
                MessageLanguageProblem::StandardLanguage.message()
            )]
        );
    }
    // Every problem of one call is named, each on its field.
    let err = svc
        .add_language("ar", " \t ", "fr", "alice")
        .await
        .unwrap_err();
    assert_eq!(
        refused(err)
            .into_iter()
            .map(|(field, _)| field)
            .collect::<Vec<_>>(),
        ["code", "name", "fallbackLocale"]
    );

    // The name: trimmed, 1 to 60 characters (not bytes), no control character.
    let sixty = "語".repeat(MAX_LANGUAGE_NAME_CHARS);
    let added = svc
        .add_language("fr", &format!("  {sixty}  "), "ja", "alice")
        .await
        .unwrap();
    assert_eq!(added.after.unwrap().name, sixty);
    for (name, problem) in [
        ("", "empty_name"),
        ("   ", "empty_name"),
        (&format!("{sixty}語")[..], "name_too_long"),
        ("Fran\nçais", "invalid_name_character"),
        ("Fran\tçais", "invalid_name_character"),
        ("Fran\u{0}çais", "invalid_name_character"),
        ("Fran\u{7f}çais", "invalid_name_character"),
        ("Fran\u{85}çais", "invalid_name_character"),
        ("Fran\u{2028}çais", "invalid_name_character"),
    ] {
        let err = svc
            .add_language("de", name, "en", "alice")
            .await
            .unwrap_err();
        let expected = [
            MessageLanguageProblem::EmptyName,
            MessageLanguageProblem::NameTooLong,
            MessageLanguageProblem::InvalidNameCharacter,
        ]
        .into_iter()
        .find(|p| p.code() == problem)
        .unwrap();
        assert_eq!(
            refused(err),
            [("name".to_string(), expected.message())],
            "{name:?}"
        );
    }
    // The fallback: a catalog locale, compared exactly.
    for fallback in ["", "fr", "JA", "de"] {
        let err = svc
            .add_language("de", "Deutsch", fallback, "alice")
            .await
            .unwrap_err();
        assert_eq!(refused(err)[0].0, "fallbackLocale", "{fallback:?}");
    }
    // The same language again, in another case.
    let err = svc
        .add_language("FR", "Français", "en", "alice")
        .await
        .unwrap_err();
    assert_eq!(
        refused(err),
        [(
            "code".to_string(),
            MessageLanguageProblem::AlreadyExists.message()
        )]
    );
    assert_eq!(svc.list_languages().await.unwrap().len(), 1);
}

#[tokio::test]
async fn at_most_twenty_languages() {
    let svc = languages_service().await;
    for index in 0..MAX_MESSAGE_LANGUAGES {
        let code = format!("fr-{:03}", index + 1);
        svc.add_language(&code, "x", "en", "alice").await.unwrap();
    }
    let err = svc
        .add_language("de", "Deutsch", "en", "alice")
        .await
        .unwrap_err();
    assert_eq!(
        field_errors(err),
        [(
            "code".to_string(),
            MessageLanguageProblem::TooMany.message()
        )]
    );
    // One removed, one fits again.
    let revision = revision_of(&svc, "fr-001").await;
    let texts = texts_of(&svc, "fr-001").await;
    svc.remove_language("fr-001", &revision, &texts)
        .await
        .unwrap();
    svc.add_language("de", "Deutsch", "en", "alice")
        .await
        .unwrap();
    let codes: Vec<String> = svc
        .list_languages()
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.language.code)
        .collect();
    assert_eq!(codes.len(), MAX_MESSAGE_LANGUAGES);
    assert!(codes.windows(2).all(|pair| pair[0] < pair[1]), "by code");
}

// --- the whole life of a language, on both backends -----------------------------

async fn language_round_trip(svc: &MessageOverridesService, db: &Db) {
    // Added: unpublished, the code canonical.
    let added = svc
        .add_language("zh-hans", " 简体中文 ", "ja", "alice")
        .await
        .unwrap();
    assert_eq!(added.code, "zh-Hans");
    assert_eq!(added.before, None);
    let language = added.after.unwrap();
    assert_eq!(
        (
            language.code.as_str(),
            language.name.as_str(),
            language.fallback_locale.as_str(),
            language.published,
            language.updated_by.as_str(),
        ),
        ("zh-Hans", "简体中文", "ja", false, "alice")
    );
    assert!(!language.updated_at.is_empty());
    let first = language.revision;
    svc.add_language("de", "Deutsch", "en", "alice")
        .await
        .unwrap();

    // Texts: of an added language (also an unpublished one), not of another.
    let changes = svc
        .save(
            &[
                input("zh-Hans", "greeting.plain", "欢迎"),
                input("zh-Hans", "greeting.hello", "你好，{name}"),
                input("de", "greeting.plain", "Willkommen"),
                input("ja", "greeting.plain", "いらっしゃいませ"),
            ],
            "alice",
        )
        .await
        .unwrap();
    assert_eq!(changes.len(), 4);
    // The standard text an added language is compared with is the base
    // locale's, so its texts do not ask for a look right after the save.
    let rows = svc.list().await.unwrap().rows;
    assert_eq!(rows.len(), 4);
    for row in rows {
        assert_eq!(row.status, MessageOverrideStatus::Active, "{row:?}");
        if row.locale != "ja" {
            assert_eq!(
                row.standard_text.as_deref(),
                svc.catalog().standard_text("en", &row.key)
            );
        }
    }
    for locale in ["fr", "zh-hans", "zh-Hant"] {
        let err = svc
            .save(
                &[
                    input("ja", "list.range", "{from}{to}{total}"),
                    input(locale, "greeting.plain", "x"),
                ],
                "alice",
            )
            .await
            .unwrap_err();
        assert_eq!(
            field_errors(err),
            [(
                format!("{locale}/greeting.plain"),
                MessageOverrideProblem::LocaleNotAccepted.message()
            )],
            "{locale}"
        );
    }
    // A save refused for another reason names the unknown locale as well.
    let err = svc
        .save(
            &[
                input("ja", "no.such.key", "x"),
                input("fr", "greeting.plain", "x"),
                input("de", "greeting.plain", "x"),
            ],
            "alice",
        )
        .await
        .unwrap_err();
    assert_eq!(
        field_errors(err)
            .into_iter()
            .map(|(field, _)| field)
            .collect::<Vec<_>>(),
        ["ja/no.such.key", "fr/greeting.plain"]
    );
    // All or nothing: the valid entry of the refused saves was not written.
    assert_eq!(svc.list().await.unwrap().rows.len(), 4);
    // The other checks of a save still apply to an added language.
    assert!(svc
        .save(&[input("de", "greeting.hello", "Hallo")], "alice")
        .await
        .is_err());
    assert!(svc
        .save(&[input("de", "editor.title", "x")], "alice")
        .await
        .is_err());

    // Rows that are not served do not count as translated.
    raw_text(db, "zh-Hans", "list.range", "no placeholders").await;
    raw_text(db, "zh-Hans", "gone.key", "x").await;
    raw_text(db, "zh-Hans", "editor.title", "x").await;
    // A text of a locale that is neither the catalog's nor a language.
    raw_text(db, "it", "greeting.plain", "Benvenuto").await;

    let list = svc.list_languages().await.unwrap();
    assert_eq!(
        list.iter()
            .map(|row| (row.language.code.as_str(), row.translated, row.translatable))
            .collect::<Vec<_>>(),
        // `editor.title` is excluded: 3 of the catalog's 4 keys.
        [("de", 1, 3), ("zh-Hans", 2, 3)]
    );

    // Nothing of a language in preparation is served.
    let delivery = svc.delivery_with_languages().await.unwrap();
    assert_eq!(delivery.languages.as_deref(), Some(&[][..]));
    assert_eq!(
        delivery.overrides.keys().collect::<Vec<_>>(),
        ["ja"],
        "only the catalog's locales"
    );
    assert_eq!(svc.delivery().await.unwrap().overrides, delivery.overrides);

    // An update names the revision it saw.
    let stale = svc
        .update_language("zh-Hans", "1", &settings("中文", "en", true), "bob")
        .await
        .unwrap_err();
    match stale {
        BantoError::Conflict { current, .. } => {
            let current = current.expect("the language as it is");
            assert_eq!(current["revision"], first);
            assert_eq!(current["name"], "简体中文");
        }
        other => panic!("expected a conflict, got {other:?}"),
    }
    // Published while texts are still missing; looked up in any case.
    let updated = svc
        .update_language("ZH-HANS", &first, &settings(" 中文 ", "en", true), "bob")
        .await
        .unwrap();
    let (before, after) = (updated.before.unwrap(), updated.after.unwrap());
    assert_eq!(
        (
            before.name.as_str(),
            before.fallback_locale.as_str(),
            before.published,
            before.revision.as_str()
        ),
        ("简体中文", "ja", false, first.as_str())
    );
    assert_eq!(
        (
            after.name.as_str(),
            after.fallback_locale.as_str(),
            after.published,
            after.updated_by.as_str()
        ),
        ("中文", "en", true, "bob")
    );
    assert_eq!(after.code, "zh-Hans", "the code never changes");
    let second = after.revision;
    assert_ne!(second, first);
    // The same values again: written all the same (like a save of a text).
    let again = svc
        .update_language("zh-Hans", &second, &settings("中文", "en", true), "carol")
        .await
        .unwrap();
    let again = again.after.unwrap();
    assert_eq!(again.updated_by, "carol");
    let third = again.revision;
    assert!(third != second && third != first);
    // A refused update writes nothing.
    for bad in [settings("", "en", true), settings("中文", "fr", true)] {
        assert!(matches!(
            svc.update_language("zh-Hans", &third, &bad, "bob").await,
            Err(BantoError::Validation { .. })
        ));
    }
    assert!(matches!(
        svc.update_language("fr", "1", &settings("x", "en", true), "bob")
            .await,
        Err(BantoError::NotFound { .. })
    ));

    // Served now: the published language and its texts in use, not `de`'s.
    let delivery = svc.delivery_with_languages().await.unwrap();
    let published = delivery.languages.clone().unwrap();
    assert_eq!(published.len(), 1);
    assert_eq!(
        (
            published[0].code.as_str(),
            published[0].name.as_str(),
            published[0].fallback_locale.as_str()
        ),
        ("zh-Hans", "中文", "en")
    );
    assert_eq!(
        delivery.overrides.keys().collect::<Vec<_>>(),
        ["ja", "zh-Hans"]
    );
    assert_eq!(
        delivery.overrides["zh-Hans"].keys().collect::<Vec<_>>(),
        ["greeting.hello", "greeting.plain"]
    );
    assert_eq!(svc.delivery().await.unwrap().overrides, delivery.overrides);
    // Taken back: not served any more.
    let taken_back = svc
        .update_language("zh-Hans", &third, &settings("中文", "en", false), "bob")
        .await
        .unwrap();
    let last = taken_back.after.unwrap().revision;
    let delivery = svc.delivery_with_languages().await.unwrap();
    assert_eq!(delivery.languages.as_deref(), Some(&[][..]));
    assert!(!delivery.overrides.contains_key("zh-Hans"));

    // A removal names the revision too, and takes the texts with it - the
    // ones that were not served as well, and nobody else's.
    let texts = texts_of(svc, "zh-Hans").await;
    assert!(matches!(
        svc.remove_language("zh-Hans", &third, &texts).await,
        Err(BantoError::Conflict { .. })
    ));
    assert_eq!(svc.list_languages().await.unwrap().len(), 2);
    let removed = svc.remove_language("zh-hans", &last, &texts).await.unwrap();
    assert_eq!(removed.code, "zh-Hans");
    assert_eq!(removed.removed_overrides, 5);
    assert_eq!(removed.before.unwrap().revision, last);
    assert_eq!(removed.after, None);
    let left: Vec<(String, String)> = svc
        .list()
        .await
        .unwrap()
        .rows
        .into_iter()
        .map(|row| (row.locale, row.key))
        .collect();
    assert_eq!(
        left,
        [
            ("de".to_string(), "greeting.plain".to_string()),
            ("it".to_string(), "greeting.plain".to_string()),
            ("ja".to_string(), "greeting.plain".to_string()),
        ]
    );
    assert!(matches!(
        svc.remove_language("zh-Hans", &last, &texts).await,
        Err(BantoError::NotFound { .. })
    ));
    // Its texts cannot be saved any more.
    assert!(svc
        .save(&[input("zh-Hans", "greeting.plain", "欢迎")], "alice")
        .await
        .is_err());
    // Added again, it starts over.
    let again = svc
        .add_language("zh-Hans", "中文", "en", "alice")
        .await
        .unwrap();
    let again = again.after.unwrap();
    assert_eq!(svc.list_languages().await.unwrap()[1].translated, 0);
    // A screen opened before the removal cannot touch the new one or its
    // texts, whichever revision it saw.
    svc.save(&[input("zh-Hans", "greeting.plain", "您好")], "alice")
        .await
        .unwrap();
    let texts = texts_of(svc, "zh-Hans").await;
    for seen in [&first, &second, &third, &last] {
        assert!(matches!(
            svc.update_language("zh-Hans", seen, &settings("x", "ja", true), "bob")
                .await,
            Err(BantoError::Conflict { .. })
        ));
        assert!(matches!(
            svc.remove_language("zh-Hans", seen, &texts).await,
            Err(BantoError::Conflict { .. })
        ));
    }
    let list = svc.list_languages().await.unwrap();
    assert_eq!((&list[1].language, list[1].translated), (&again, 1));
}

#[tokio::test]
async fn the_life_of_a_language_on_sqlite() {
    let db = sqlite_db_with_languages().await;
    language_round_trip(&languages_on(&db), &db).await;
}

/// The language `fr`, every stored row, how many of them are `fr`'s and what
/// the row list recognises them by, as compared before and after a refused
/// removal.
#[derive(Debug, PartialEq)]
struct Fr {
    row: MessageLanguageRow,
    rows: Vec<String>,
    stored: usize,
    texts: String,
}

async fn fr_and_rows(svc: &MessageOverridesService) -> Fr {
    let list = svc.list_languages().await.unwrap();
    let row = list.into_iter().find(|row| row.language.code == "fr");
    let listed = svc.list().await.unwrap();
    let stored = listed.rows.iter().filter(|row| row.locale == "fr").count();
    let texts = listed
        .texts_revisions
        .get("fr")
        .cloned()
        .unwrap_or_default();
    let rows = listed
        .rows
        .into_iter()
        .map(|row| format!("{}/{}={}", row.locale, row.key, row.text))
        .collect();
    Fr {
        row: row.expect("the language"),
        rows,
        stored,
        texts,
    }
}

/// A removal is confirmed with a count of texts. It goes through only while
/// the stored texts are still the ones that were counted: a text added,
/// reworded (the count stays) or removed since then stops it, and nothing
/// is removed. Starts with no language `fr` and leaves none.
async fn a_removal_names_the_texts_it_saw(svc: &MessageOverridesService, db: &Db) {
    svc.add_language("fr", "Français", "en", "alice")
        .await
        .unwrap();
    // No text yet: that is a state too.
    let empty = fr_and_rows(svc).await;
    assert_eq!((empty.stored, empty.texts.as_str()), (0, ""));
    svc.save(&[input("fr", "greeting.plain", "Bienvenue")], "alice")
        .await
        .unwrap();
    // A row no screen lists (its key is not in the catalog) counts too.
    raw_text(db, "fr", "gone.key", "vieux").await;
    // Another language's texts do not.
    svc.save(&[input("ja", "greeting.plain", "ようこそ")], "alice")
        .await
        .unwrap();
    let seen = fr_and_rows(svc).await;
    assert_eq!((seen.stored, seen.row.translated), (2, 1));
    assert_ne!(seen.texts, empty.texts);
    let revision = seen.row.language.revision.clone();

    // Each step changes the texts, checks that the removal is refused with
    // nothing changed, and puts the texts back as they were seen.
    async fn refused(svc: &MessageOverridesService, seen: &Fr, what: &str) {
        let before = fr_and_rows(svc).await;
        assert_ne!(before.texts, seen.texts, "{what}");
        match svc
            .remove_language("fr", &seen.row.language.revision, &seen.texts)
            .await
        {
            Err(BantoError::Conflict { current, .. }) => assert_eq!(
                current,
                Some(serde_json::to_value(&seen.row.language).unwrap()),
                "{what}"
            ),
            other => panic!("{what}: {other:?}"),
        }
        assert_eq!(fr_and_rows(svc).await, before, "{what}");
    }

    // A text added after the count.
    svc.save(&[input("fr", "greeting.hello", "Bonjour {name}")], "bob")
        .await
        .unwrap();
    refused(svc, &seen, "added").await;
    svc.reset("fr", "greeting.hello").await.unwrap();
    assert_eq!(fr_and_rows(svc).await.texts, seen.texts);

    // A text reworded: as many texts as before.
    svc.save(&[input("fr", "greeting.plain", "Salut")], "bob")
        .await
        .unwrap();
    assert_eq!(fr_and_rows(svc).await.stored, seen.stored);
    refused(svc, &seen, "reworded").await;
    // Saved again with the words that were seen: the same texts (the rule
    // of a text's own revision), although the row was written twice.
    svc.save(&[input("fr", "greeting.plain", "Bienvenue")], "bob")
        .await
        .unwrap();
    assert_eq!(fr_and_rows(svc).await.texts, seen.texts);

    // One text swapped for another: the count stays here too.
    svc.reset("fr", "greeting.plain").await.unwrap();
    svc.save(&[input("fr", "greeting.hello", "{name}")], "bob")
        .await
        .unwrap();
    assert_eq!(fr_and_rows(svc).await.stored, seen.stored);
    refused(svc, &seen, "swapped").await;
    svc.reset("fr", "greeting.hello").await.unwrap();
    svc.save(&[input("fr", "greeting.plain", "Bienvenue")], "bob")
        .await
        .unwrap();

    // A text removed - the one no screen lists.
    svc.reset("fr", "gone.key").await.unwrap();
    refused(svc, &seen, "removed").await;
    raw_text(db, "fr", "gone.key", "vieux").await;
    assert_eq!(fr_and_rows(svc).await.texts, seen.texts);

    // The texts as seen, but not the language's own revision.
    assert!(matches!(
        svc.remove_language("fr", "another", &seen.texts).await,
        Err(BantoError::Conflict { .. })
    ));
    assert_eq!(fr_and_rows(svc).await.rows.len(), 3);

    // Both as seen: removed, with its two texts and nobody else's.
    let removed = svc
        .remove_language("fr", &revision, &seen.texts)
        .await
        .unwrap();
    assert_eq!(removed.removed_overrides, 2);
    assert_eq!(
        svc.list().await.unwrap().rows.len(),
        1,
        "the other language's text stays"
    );
    svc.reset("ja", "greeting.plain").await.unwrap();
}

/// The row list carries what each locale's texts are recognised by, computed
/// from the rows of that same answer: a locale without a row is not in it,
/// an add or a same-count rewording changes only that locale's value, and
/// "no texts" is the empty string, which a removal accepts only when there
/// really are none.
async fn the_row_list_carries_the_texts_revisions(svc: &MessageOverridesService) {
    use crate::message_overrides::languages::texts_revision;
    svc.add_language("fr", "Français", "en", "alice")
        .await
        .unwrap();
    let listed = svc.list().await.unwrap();
    assert!(listed.texts_revisions.is_empty());
    assert_eq!(texts_of(svc, "fr").await, "");

    // No text: "" removes the language.
    let revision = revision_of(svc, "fr").await;
    let removed = svc.remove_language("fr", &revision, "").await.unwrap();
    assert_eq!(removed.removed_overrides, 0);

    svc.add_language("fr", "Français", "en", "alice")
        .await
        .unwrap();
    svc.save(&[input("fr", "greeting.plain", "Bienvenue")], "alice")
        .await
        .unwrap();
    svc.save(&[input("ja", "greeting.plain", "ようこそ")], "alice")
        .await
        .unwrap();
    let one = svc.list().await.unwrap();
    // The value is what the rows of the same answer give.
    let expected = |locale: &str| {
        texts_revision(
            one.rows
                .iter()
                .filter(|row| row.locale == locale)
                .map(|row| (row.key.as_str(), row.text.as_str())),
        )
    };
    assert_eq!(
        one.texts_revisions
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["fr", "ja"]
    );
    assert_eq!(one.texts_revisions["fr"], expected("fr"));
    assert_eq!(one.texts_revisions["ja"], expected("ja"));
    assert_ne!(one.texts_revisions["fr"], "");

    // One text: "" is a conflict and nothing is removed.
    let revision = revision_of(svc, "fr").await;
    assert!(matches!(
        svc.remove_language("fr", &revision, "").await,
        Err(BantoError::Conflict { .. })
    ));
    assert_eq!(texts_of(svc, "fr").await, one.texts_revisions["fr"]);

    // Added: fr changes, ja does not.
    svc.save(&[input("fr", "greeting.hello", "Bonjour {name}")], "bob")
        .await
        .unwrap();
    let two = svc.list().await.unwrap();
    assert_ne!(two.texts_revisions["fr"], one.texts_revisions["fr"]);
    assert_eq!(two.texts_revisions["ja"], one.texts_revisions["ja"]);
    svc.reset("fr", "greeting.hello").await.unwrap();
    // Reworded with the same count: fr changes, ja does not.
    svc.save(&[input("fr", "greeting.plain", "Salut")], "bob")
        .await
        .unwrap();
    let three = svc.list().await.unwrap();
    assert_ne!(three.texts_revisions["fr"], one.texts_revisions["fr"]);
    assert_eq!(three.texts_revisions["ja"], one.texts_revisions["ja"]);
    // Back to the words that were seen: the value comes back.
    svc.save(&[input("fr", "greeting.plain", "Bienvenue")], "bob")
        .await
        .unwrap();
    assert_eq!(texts_of(svc, "fr").await, one.texts_revisions["fr"]);
    // The last text gone: the locale leaves the table.
    svc.reset("fr", "greeting.plain").await.unwrap();
    assert!(!svc.list().await.unwrap().texts_revisions.contains_key("fr"));
    svc.reset("ja", "greeting.plain").await.unwrap();
    let revision = revision_of(svc, "fr").await;
    svc.remove_language("fr", &revision, "").await.unwrap();
}

#[tokio::test]
async fn the_row_list_carries_the_texts_revisions_on_sqlite() {
    let db = sqlite_db_with_languages().await;
    the_row_list_carries_the_texts_revisions(&languages_on(&db)).await;
}

#[tokio::test]
async fn a_removal_names_the_texts_it_saw_on_sqlite() {
    let db = sqlite_db_with_languages().await;
    a_removal_names_the_texts_it_saw(&languages_on(&db), &db).await;
}

#[test]
fn the_texts_revision_does_not_depend_on_the_order_and_tells_keys_apart() {
    use crate::message_overrides::languages::texts_revision;
    let a = texts_revision([("a", "x"), ("b", "y")]);
    assert_eq!(a, texts_revision([("b", "y"), ("a", "x")]));
    assert_eq!(a.len(), 64);
    // The same words under other keys, and a key that ends where another
    // begins.
    assert_ne!(a, texts_revision([("a", "y"), ("b", "x")]));
    assert_ne!(
        texts_revision([("ab", "x")]),
        texts_revision([("a", "x"), ("b", "x")])
    );
    assert_ne!(texts_revision([]), texts_revision([("a", "")]));
}

#[tokio::test]
async fn a_fallback_the_catalog_lost_is_served_as_the_base_locale() {
    let db = sqlite_db_with_languages().await;
    let svc = languages_on(&db);
    sqlx::query(
        "INSERT INTO message_languages (code, name, fallback_locale, published, revision, updated_by) \
         VALUES ('fr', 'Français', 'es', 1, 'r', 'raw')",
    )
    .execute(db.as_sqlite().unwrap())
    .await
    .unwrap();
    let delivery = svc.delivery_with_languages().await.unwrap();
    assert_eq!(delivery.languages.unwrap()[0].fallback_locale, "en");
    // The admin's list shows what is stored.
    assert_eq!(
        svc.list_languages().await.unwrap()[0]
            .language
            .fallback_locale,
        "es"
    );
}

// --- a service without `with_languages` -----------------------------------------

#[tokio::test]
async fn without_with_languages_nothing_changes_and_the_table_is_not_needed() {
    // No `message_languages` table at all.
    let db = sqlite_db().await;
    let svc = service_on(&db);
    assert!(!svc.languages_enabled());

    svc.save(&[input("ja", "greeting.plain", "やあ")], "alice")
        .await
        .unwrap();
    // The locales of a save are the wiring's list, as before.
    assert_eq!(
        problems(&svc, &[input("fr", "greeting.plain", "Bienvenue")]),
        ["locale_not_accepted"]
    );
    let any = service_on(&db).with_accepted_locales(AcceptedLocales::AnyWellFormed);
    any.save(&[input("fr", "greeting.plain", "Bienvenue")], "alice")
        .await
        .unwrap();
    assert_eq!(svc.list().await.unwrap().rows.len(), 2);

    // Served as before: every locale, and the JSON has no new member.
    let delivery = svc.delivery().await.unwrap();
    assert_eq!(delivery.overrides.keys().collect::<Vec<_>>(), ["fr", "ja"]);
    let with_languages = svc.delivery_with_languages().await.unwrap();
    assert_eq!(with_languages.languages, None);
    let json = serde_json::to_value(&with_languages).unwrap();
    assert_eq!(json, serde_json::to_value(&delivery).unwrap());
    assert_eq!(
        json.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["fingerprint", "overrides"]
    );

    svc.reset("ja", "greeting.plain").await.unwrap();
    svc.reset_locale("fr").await.unwrap();

    // The language methods say why they do not work.
    assert!(matches!(
        svc.list_languages().await,
        Err(BantoError::Other(_))
    ));
    assert!(matches!(
        svc.add_language("fr", "Français", "en", "alice").await,
        Err(BantoError::Other(_))
    ));
    assert!(matches!(
        svc.update_language("fr", "1", &settings("x", "en", true), "alice")
            .await,
        Err(BantoError::Other(_))
    ));
    assert!(matches!(
        svc.remove_language("fr", "1", "t").await,
        Err(BantoError::Other(_))
    ));
}

#[tokio::test]
async fn with_languages_the_wirings_list_of_locales_is_not_looked_at() {
    let db = sqlite_db_with_languages().await;
    let svc = languages_on(&db).with_accepted_locales(AcceptedLocales::AnyWellFormed);
    assert!(svc
        .save(&[input("fr", "greeting.plain", "Bienvenue")], "alice")
        .await
        .is_err());
    // `check` reads nothing: a locale that may be a language passes it, a
    // malformed one does not.
    assert!(problems(&svc, &[input("fr", "greeting.plain", "Bienvenue")]).is_empty());
    assert_eq!(
        problems(&svc, &[input("f", "greeting.plain", "Bienvenue")]),
        ["malformed_locale"]
    );
    let narrowed = languages_on(&db).with_accepted_locales(AcceptedLocales::Listed(Vec::new()));
    narrowed
        .save(&[input("ja", "greeting.plain", "やあ")], "alice")
        .await
        .unwrap();
}

#[test]
fn the_wire_names_of_a_language_are_camel_case() {
    let language = MessageLanguage {
        code: "fr".to_string(),
        name: "Français".to_string(),
        fallback_locale: "en".to_string(),
        published: true,
        revision: "r2".to_string(),
        updated_by: "alice".to_string(),
        updated_at: "2026-12-17 00:00:00".to_string(),
    };
    let row = MessageLanguageRow {
        language,
        translated: 1,
        translatable: 3,
    };
    assert_eq!(
        serde_json::to_value(&row).unwrap(),
        json!({
            "code": "fr",
            "name": "Français",
            "fallbackLocale": "en",
            "published": true,
            "revision": "r2",
            "updatedBy": "alice",
            "updatedAt": "2026-12-17 00:00:00",
            "translated": 1,
            "translatable": 3,
        })
    );
    let delivery = MessageLanguagesDelivery {
        fingerprint: "f".to_string(),
        overrides: BTreeMap::new(),
        languages: Some(vec![PublishedMessageLanguage {
            code: "fr".to_string(),
            name: "Français".to_string(),
            fallback_locale: "en".to_string(),
        }]),
    };
    assert_eq!(
        serde_json::to_value(&delivery).unwrap(),
        json!({
            "fingerprint": "f",
            "overrides": {},
            "languages": [{ "code": "fr", "name": "Français", "fallbackLocale": "en" }],
        })
    );
    let parsed: MessageLanguageSettings =
        serde_json::from_value(json!({ "name": "x", "fallbackLocale": "en", "published": false }))
            .unwrap();
    assert_eq!(parsed, settings("x", "en", false));
    assert!(serde_json::from_value::<MessageLanguageSettings>(
        json!({ "name": "x", "fallbackLocale": "en", "published": false, "code": "de" })
    )
    .is_err());
}

#[cfg(feature = "postgres")]
mod pg_message_overrides {
    use super::*;

    /// Wait until some statement waits for a lock `pid` holds.
    async fn until_blocked_by(pool: &sqlx::PgPool, pid: i32) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE $1 = ANY(pg_blocking_pids(pid))",
            )
            .bind(pid)
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting > 0 {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "nothing ever waited for the other writer"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    async fn orphans(pool: &sqlx::PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM message_overrides o WHERE o.locale NOT IN ('en', 'ja') \
             AND NOT EXISTS (SELECT 1 FROM message_languages l WHERE l.code = o.locale)",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    /// A save that is under way (its locks held by hand) while a removal
    /// starts: the removal waits, then sees the text the save committed -
    /// not one of the texts it was confirmed with - and removes nothing.
    /// Confirmed again, it removes that text too.
    async fn a_removal_waits_for_a_save(svc: &MessageOverridesService, db: &Db) {
        let pool = db.as_postgres().unwrap();
        svc.add_language("fr", "Français", "en", "alice")
            .await
            .unwrap();
        let mut save = pool.begin().await.unwrap();
        let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *save)
            .await
            .unwrap();
        for sql in [
            "LOCK TABLE message_overrides IN SHARE ROW EXCLUSIVE MODE",
            "SELECT code FROM message_languages WHERE code = 'fr' FOR SHARE",
            "INSERT INTO message_overrides (locale, key, text, source_text, updated_by) \
             VALUES ('fr', 'greeting.plain', 'Bienvenue', '', 'bob')",
        ] {
            sqlx::query(sql).execute(&mut *save).await.unwrap();
        }
        let revision = revision_of(svc, "fr").await;
        let texts = texts_of(svc, "fr").await;
        let removal = tokio::spawn({
            let svc = svc.clone();
            let revision = revision.clone();
            async move { svc.remove_language("fr", &revision, &texts).await }
        });
        until_blocked_by(pool, pid).await;
        save.commit().await.unwrap();
        assert!(matches!(
            removal.await.unwrap(),
            Err(BantoError::Conflict { .. })
        ));
        let now = fr_and_rows(svc).await;
        assert_eq!((now.stored, now.rows.len()), (1, 1));
        let removed = svc
            .remove_language("fr", &revision, &now.texts)
            .await
            .unwrap();
        assert_eq!(removed.removed_overrides, 1);
        assert_eq!(orphans(pool).await, 0);
    }

    /// A removal that is under way (by hand) while a save of a text of that
    /// language starts: the save waits, then is refused - nothing is left.
    async fn a_save_waits_for_a_removal(svc: &MessageOverridesService, db: &Db) {
        let pool = db.as_postgres().unwrap();
        svc.add_language("fr", "Français", "en", "alice")
            .await
            .unwrap();
        let mut removal = pool.begin().await.unwrap();
        let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *removal)
            .await
            .unwrap();
        for sql in [
            "LOCK TABLE message_overrides IN SHARE ROW EXCLUSIVE MODE",
            "DELETE FROM message_languages WHERE code = 'fr'",
            "DELETE FROM message_overrides WHERE locale = 'fr'",
        ] {
            sqlx::query(sql).execute(&mut *removal).await.unwrap();
        }
        let save = tokio::spawn({
            let svc = svc.clone();
            async move {
                svc.save(&[input("fr", "greeting.plain", "Bienvenue")], "carol")
                    .await
            }
        });
        until_blocked_by(pool, pid).await;
        removal.commit().await.unwrap();
        let refused = save.await.unwrap().unwrap_err();
        assert_eq!(
            field_errors(refused),
            [(
                "fr/greeting.plain".to_string(),
                MessageOverrideProblem::LocaleNotAccepted.message()
            )]
        );
        assert_eq!(orphans(pool).await, 0);
    }

    /// Saves and removals of the same language at the same time, through the
    /// service: each save is written or refused, none fails otherwise (no
    /// deadlock), and no text is left without its language. The removal was
    /// confirmed with no texts: it goes through only when no save got in
    /// first, and otherwise removes nothing.
    async fn saves_and_removals_at_once(svc: &MessageOverridesService, db: &Db) {
        let pool = db.as_postgres().unwrap();
        for round in 0..10 {
            svc.add_language("fr", "Français", "en", "alice")
                .await
                .unwrap();
            let mut saves = Vec::new();
            for key in ["greeting.plain", "greeting.hello", "list.range"] {
                let svc = svc.clone();
                saves.push(tokio::spawn(async move {
                    let text = match key {
                        "greeting.hello" => "{name}",
                        "list.range" => "{from}{to}{total}",
                        _ => "x",
                    };
                    svc.save(&[input("fr", key, text)], "carol").await
                }));
            }
            let revision = revision_of(svc, "fr").await;
            let texts = texts_of(svc, "fr").await;
            let removal = tokio::spawn({
                let svc = svc.clone();
                let revision = revision.clone();
                async move { svc.remove_language("fr", &revision, &texts).await }
            });
            let mut written = 0;
            for save in saves {
                match save.await.unwrap() {
                    Ok(_) => written += 1,
                    Err(BantoError::Validation { .. }) => {}
                    Err(other) => panic!("round {round}: {other:?}"),
                }
            }
            match removal.await.unwrap() {
                // Before every save that was written: each of those was
                // refused instead, or none was written at all.
                Ok(removed) => {
                    assert_eq!(removed.removed_overrides, 0, "round {round}");
                    assert_eq!(written, 0, "round {round}");
                }
                // A save got in first: everything is still there.
                Err(BantoError::Conflict { .. }) => {
                    let now = fr_and_rows(svc).await;
                    assert_eq!(now.stored, written, "round {round}");
                    assert_eq!(now.rows.len(), written, "round {round}");
                    assert!(written > 0, "round {round}");
                    let removed = svc
                        .remove_language("fr", &revision, &now.texts)
                        .await
                        .unwrap();
                    assert_eq!(removed.removed_overrides, written, "round {round}");
                }
                Err(other) => panic!("round {round}: {other:?}"),
            }
            assert_eq!(orphans(pool).await, 0, "round {round}");
        }
    }

    #[tokio::test]
    async fn languages_on_postgres() {
        let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
            return;
        };
        // A schema of its own (as the parent's test).
        let schema = format!("banto_1266_languages_{}", std::process::id());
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
        for ddl in [PG_DDL, PG_LANGUAGES_DDL] {
            sqlx::query(ddl)
                .execute(db.as_postgres().unwrap())
                .await
                .unwrap();
        }

        let svc = languages_on(&db);
        language_round_trip(&svc, &db).await;
        for sql in [
            "DELETE FROM message_overrides",
            "DELETE FROM message_languages",
        ] {
            sqlx::query(sql)
                .execute(db.as_postgres().unwrap())
                .await
                .unwrap();
        }
        a_removal_names_the_texts_it_saw(&svc, &db).await;
        the_row_list_carries_the_texts_revisions(&svc).await;
        a_removal_waits_for_a_save(&svc, &db).await;
        a_save_waits_for_a_removal(&svc, &db).await;
        saves_and_removals_at_once(&svc, &db).await;

        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP SCHEMA IF EXISTS {schema} CASCADE"
        )))
        .execute(admin.as_postgres().unwrap())
        .await
        .unwrap();
    }
}

fn stored_language(name: &str, published: bool, revision: &str, by: &str) -> MessageLanguage {
    MessageLanguage {
        code: "fr".to_string(),
        name: name.to_string(),
        fallback_locale: "en".to_string(),
        published,
        revision: revision.to_string(),
        updated_by: by.to_string(),
        updated_at: "2026-12-17 00:00:00".to_string(),
    }
}

#[test]
fn the_audit_detail_of_a_language_compares_name_fallback_and_published_only() {
    let first = stored_language("Francais", false, "r1", "alice");
    let mut second = stored_language("Français", true, "r2", "bob");
    second.fallback_locale = "ja".to_string();

    // An addition: every side-less value is null.
    let added = MessageLanguageChange {
        code: "fr".to_string(),
        before: None,
        after: Some(first.clone()),
        removed_overrides: 0,
    };
    let detail = message_language_audit_detail(&added);
    assert_eq!(
        detail,
        json!({ "changes": [
            { "field": "/fallbackLocale", "before": null, "after": "en" },
            { "field": "/name", "before": null, "after": "Francais" },
            { "field": "/published", "before": null, "after": false },
        ] })
    );

    // An update: the revision, who and when are not in it.
    let updated = MessageLanguageChange {
        code: "fr".to_string(),
        before: Some(first.clone()),
        after: Some(second.clone()),
        removed_overrides: 0,
    };
    let detail = message_language_audit_detail(&updated);
    assert_eq!(
        detail,
        json!({ "changes": [
            { "field": "/fallbackLocale", "before": "en", "after": "ja" },
            { "field": "/name", "before": "Francais", "after": "Français" },
            { "field": "/published", "before": false, "after": true },
        ] })
    );
    let text = detail.to_string();
    assert!(!text.contains("r1") && !text.contains("alice") && !text.contains("2026"));

    // An update that changes nothing but the revision: no change, no count.
    let mut same = first.clone();
    same.revision = "r9".to_string();
    same.updated_by = "carol".to_string();
    let unchanged = MessageLanguageChange {
        code: "fr".to_string(),
        before: Some(first.clone()),
        after: Some(same),
        removed_overrides: 0,
    };
    assert_eq!(
        message_language_audit_detail(&unchanged),
        json!({ "changes": [] })
    );

    // A removal: the values go to null, and the texts that went are counted.
    let removed = MessageLanguageChange {
        code: "fr".to_string(),
        before: Some(second),
        after: None,
        removed_overrides: 7,
    };
    let detail = message_language_audit_detail(&removed);
    assert_eq!(detail["removedOverrides"], json!(7));
    assert_eq!(detail["changes"].as_array().unwrap().len(), 3);
    assert_eq!(
        detail["changes"][1],
        json!({ "field": "/name", "before": "Français", "after": null })
    );
}
