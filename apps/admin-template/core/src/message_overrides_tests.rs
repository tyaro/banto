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
    MessageOverrideStatus,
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
