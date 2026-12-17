//! Message overrides (Issue #1266, ADR-0044) as THIS app wires them: the
//! catalog built from `messages/*.json`, and the table of the real
//! migrations (the standard set here; the joiner set calls
//! [`round_trip_on`] from `joiner_set_tests.rs`). The service's own rules
//! are tested in `banto-admin-services`.
//!
//! No test here names a key of the template (a `pnpm scaffold` preset
//! removes whole groups of keys): the keys are picked from the catalog.

use banto_storage::Db;

use crate::message_overrides::{
    catalog_fingerprint, placeholder_names, MessageCatalog, MessageOverrideInput,
    MessageOverrideStatus, MessageOverridesService,
};

fn catalog() -> MessageCatalog {
    crate::message_catalog().expect("messages/*.json make a catalog")
}

fn is_excluded(key: &str) -> bool {
    crate::MESSAGE_OVERRIDE_EXCLUDED_PREFIXES
        .iter()
        .any(|prefix| key.starts_with(prefix))
}

/// A key that can be overridden and takes no placeholder, and one that takes
/// some (if the app has one).
pub(crate) fn sample_keys(catalog: &MessageCatalog) -> (String, Option<String>) {
    let usable = |with: bool| {
        catalog
            .keys()
            .find(|key| !is_excluded(key) && catalog.placeholders(key).unwrap().is_empty() != with)
            .map(str::to_string)
    };
    (
        usable(false).expect("a key without placeholders"),
        usable(true),
    )
}

/// An override of `key` that keeps its placeholders.
pub(crate) fn sample_text(catalog: &MessageCatalog, key: &str) -> String {
    let mut text = "override".to_string();
    for name in catalog.placeholders(key).unwrap() {
        text.push_str(&format!(" {{{name}}}"));
    }
    text
}

/// Save, serve, list and reset on `db` (a database the app's migrations
/// made), through the service the app opens.
pub(crate) async fn round_trip_on(db: &Db) {
    let service = crate::open_message_overrides(db).expect("open_message_overrides");
    let catalog = service.catalog().clone();
    let (plain, with_placeholders) = sample_keys(&catalog);
    let base = crate::MESSAGE_BASE_LOCALE;

    let mut entries = vec![MessageOverrideInput {
        locale: base.to_string(),
        key: plain.clone(),
        text: sample_text(&catalog, &plain),
    }];
    if let Some(key) = &with_placeholders {
        entries.push(MessageOverrideInput {
            locale: base.to_string(),
            key: key.clone(),
            text: sample_text(&catalog, key),
        });
    }
    let changes = service.save(&entries, "tester").await.expect("save");
    assert_eq!(changes.len(), entries.len());

    let delivery = service.delivery().await.expect("delivery");
    assert_eq!(delivery.fingerprint, catalog.fingerprint());
    assert_eq!(delivery.overrides[base].len(), entries.len());
    assert_eq!(delivery.overrides[base][&plain], "override");

    let list = service.list().await.expect("list");
    assert_eq!(list.rows.len(), entries.len());
    for row in &list.rows {
        assert_eq!(row.status, MessageOverrideStatus::Active);
        assert_eq!(row.updated_by, "tester");
        assert!(!row.updated_at.is_empty(), "the column's default");
        assert_eq!(
            Some(row.source_text.as_str()),
            catalog.standard_text(base, &row.key)
        );
    }

    // The primary key is (locale, key): a second save replaces the row.
    service.save(&entries[..1], "tester").await.expect("again");
    assert_eq!(service.list().await.unwrap().rows.len(), entries.len());

    assert!(service.reset(base, &plain).await.expect("reset").is_some());
    let removed = service.reset_locale(base).await.expect("reset_locale");
    assert_eq!(removed.len(), entries.len() - 1);
    assert!(service.list().await.unwrap().rows.is_empty());

    languages_round_trip_on(&service, &plain).await;
}

/// The added languages (ADR-0044 stage 4) on the real `message_languages`
/// table: add, translate, publish, remove with the texts.
async fn languages_round_trip_on(service: &MessageOverridesService, plain: &str) {
    use crate::message_overrides::MessageLanguageSettings;

    let base = crate::MESSAGE_BASE_LOCALE;
    assert!(service.languages_enabled());
    assert!(service.list_languages().await.expect("list").is_empty());
    let added = service
        .add_language("pt-br", "Português", base, "tester")
        .await
        .expect("add_language")
        .after
        .expect("the added language");
    assert_eq!(
        (added.code.as_str(), added.published),
        ("pt-BR", false),
        "the column's default"
    );
    assert!(!added.updated_at.is_empty(), "the column's default");
    let entry = MessageOverrideInput {
        locale: "pt-BR".to_string(),
        key: plain.to_string(),
        text: "override".to_string(),
    };
    service
        .save(std::slice::from_ref(&entry), "tester")
        .await
        .expect("save");
    let delivery = service.delivery_with_languages().await.expect("delivery");
    assert_eq!(delivery.languages.as_deref(), Some(&[][..]));
    assert!(delivery.overrides.is_empty(), "in preparation: not served");

    let published = service
        .update_language(
            "pt-BR",
            &added.revision,
            &MessageLanguageSettings {
                name: "Português".to_string(),
                fallback_locale: base.to_string(),
                published: true,
            },
            "tester",
        )
        .await
        .expect("update_language")
        .after
        .expect("the updated language");
    assert!(published.published);
    assert_ne!(published.revision, added.revision);
    let delivery = service.delivery_with_languages().await.expect("delivery");
    assert_eq!(delivery.languages.expect("languages")[0].code, "pt-BR");
    assert_eq!(delivery.overrides["pt-BR"][plain], "override");
    let list = service.list_languages().await.expect("list");
    assert_eq!(list[0].translated, 1);
    assert!(list[0].translatable >= 1);

    let texts = service.list().await.unwrap().texts_revisions["pt-BR"].clone();
    let removed = service
        .remove_language("pt-BR", &published.revision, &texts)
        .await
        .expect("remove_language");
    assert_eq!(removed.removed_overrides, 1);
    assert!(service.list().await.unwrap().rows.is_empty());
    assert!(service.list_languages().await.unwrap().is_empty());
}

/// Until a language is added, enabling the languages changes nothing a
/// caller can see: what a save refuses and how, and the JSON that is served.
#[tokio::test]
async fn with_no_language_added_the_service_answers_as_before() {
    let db = crate::db::migrate_memory().await.expect("migrate_memory");
    let with = crate::open_message_overrides(&db).expect("open_message_overrides");
    let without = MessageOverridesService::new(db.clone(), catalog())
        .with_excluded_prefixes(crate::MESSAGE_OVERRIDE_EXCLUDED_PREFIXES.iter().copied());
    assert!(with.languages_enabled() && !without.languages_enabled());
    let (plain, _) = sample_keys(&catalog());

    let entries = [
        MessageOverrideInput {
            locale: crate::MESSAGE_BASE_LOCALE.to_string(),
            key: plain.clone(),
            text: "override".to_string(),
        },
        MessageOverrideInput {
            locale: "fr".to_string(),
            key: plain.clone(),
            text: "override".to_string(),
        },
    ];
    let refused = |err: banto_core::BantoError| match err {
        banto_core::BantoError::Validation { field_errors } => field_errors
            .into_iter()
            .map(|e| (e.field, e.message))
            .collect::<Vec<_>>(),
        other => panic!("expected a validation error, got {other:?}"),
    };
    assert_eq!(
        refused(with.save(&entries, "tester").await.unwrap_err()),
        refused(without.save(&entries, "tester").await.unwrap_err()),
    );
    assert!(
        with.list().await.unwrap().rows.is_empty(),
        "nothing written"
    );

    with.save(&entries[..1], "tester").await.expect("save");
    let served = serde_json::to_value(with.delivery().await.unwrap()).unwrap();
    assert_eq!(
        served,
        serde_json::to_value(without.delivery().await.unwrap()).unwrap()
    );
    assert_eq!(
        served.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["fingerprint", "overrides"]
    );
    assert_eq!(
        serde_json::to_value(with.list().await.unwrap()).unwrap(),
        serde_json::to_value(without.list().await.unwrap()).unwrap()
    );
}

#[tokio::test]
async fn the_standard_set_has_the_table() {
    let db = crate::db::migrate_memory().await.expect("migrate_memory");
    round_trip_on(&db).await;
}

/// The locales' catalogs agree: the same keys, and for every key the same
/// placeholder names. A save is checked against the base locale's names, so
/// a locale whose standard text takes other names could not be overridden
/// consistently.
#[test]
fn every_locale_has_the_keys_and_placeholders_of_the_base_locale() {
    let found = catalog().inconsistencies();
    assert!(found.is_empty(), "{found:#?}");
}

/// The base locale and the list of locales are Paraglide's
/// (`project.inlang/settings.json`), so the server's fingerprint is taken
/// from the file the screen's build takes it from.
#[test]
fn the_catalog_follows_the_inlang_project() {
    let settings: serde_json::Value =
        serde_json::from_str(include_str!("../../project.inlang/settings.json")).unwrap();
    assert_eq!(settings["baseLocale"], crate::MESSAGE_BASE_LOCALE);
    let mut locales: Vec<&str> = settings["locales"]
        .as_array()
        .unwrap()
        .iter()
        .map(|locale| locale.as_str().unwrap())
        .collect();
    locales.sort_unstable();
    assert_eq!(catalog().locales(), locales);
}

/// The fingerprint is the documented rule over the base locale's file, read
/// here without the catalog (the screen's build does the same in
/// JavaScript).
#[test]
fn the_fingerprint_is_the_rule_over_the_base_locale_file() {
    let raw: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("../../messages/en.json")).unwrap();
    let mut lines = String::new();
    let mut keys: Vec<&String> = raw.keys().filter(|key| !key.starts_with('$')).collect();
    keys.sort();
    for key in keys {
        let names = placeholder_names(raw[key].as_str().unwrap());
        lines.push_str(&format!("{key}\t{}\n", names.join(",")));
    }
    let expected = catalog_fingerprint(
        raw.iter()
            .map(|(key, text)| (key.as_str(), text.as_str().unwrap())),
    );
    assert_eq!(catalog().fingerprint(), expected);
    assert_eq!(expected.len(), 64);
    // One line per key.
    assert_eq!(lines.lines().count(), catalog().keys().count());
}

/// The standard texts fit what a save accepts, so "save the standard text as
/// it is" never fails on length.
#[test]
fn every_standard_text_is_within_the_override_limit() {
    let catalog = catalog();
    for locale in catalog.locales() {
        for key in catalog.keys() {
            let text = catalog.standard_text(locale, key).unwrap();
            assert!(
                text.chars().count() <= crate::message_overrides::MAX_OVERRIDE_TEXT_CHARS,
                "{locale} {key}"
            );
        }
    }
    assert!(catalog.keys().count() <= crate::message_overrides::MAX_OVERRIDES_PER_SAVE);
}
