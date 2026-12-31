//! Service tests of the line-items sample (Issue #1360), on SQLite. The
//! PostgreSQL twins of the transaction rules are in `tests/pg_smoke.rs`
//! (`quotes_on_postgres`); the two wirings' tests are in `rest/quotes/tests.rs`
//! and `src-tauri/src/tests.rs`.

use super::*;
use crate::db::migrate_memory;
use banto_core::{FilterOp, FilterState, SortDirection, SortState};
use serde_json::{json, Value};

async fn service() -> QuotesService {
    QuotesService::new(migrate_memory().await.expect("migrate_memory"))
}

fn new_line(description: &str, quantity: i64, unit_price: i64) -> QuoteLineInput {
    QuoteLineInput {
        id: None,
        description: description.to_string(),
        quantity: Some(quantity),
        unit_price: Some(unit_price),
    }
}

fn kept_line(line: &QuoteLine) -> QuoteLineInput {
    QuoteLineInput {
        id: Some(line.id),
        description: line.description.clone(),
        quantity: Some(line.quantity),
        unit_price: Some(line.unit_price),
    }
}

fn input(title: &str, version: Option<i64>, lines: LinesInput) -> QuoteInput {
    QuoteInput {
        title: title.to_string(),
        customer: String::new(),
        issued_on: None,
        version,
        lines,
    }
}

fn rows(lines: Vec<QuoteLineInput>) -> LinesInput {
    LinesInput::Rows(lines)
}

/// A quote with three lines (2 x 1500, 1 x 800, 3 x 100 = 4100).
async fn seeded(svc: &QuotesService) -> Quote {
    svc.create(input(
        "A 社 12 月分",
        None,
        rows(vec![
            new_line("部品 A", 2, 1500),
            new_line("送料", 1, 800),
            new_line("梱包", 3, 100),
        ]),
    ))
    .await
    .expect("create")
}

/// Every row of both tables, as text: what "nothing changed" compares.
async fn dump(svc: &QuotesService) -> Vec<String> {
    let pool = svc.db.as_sqlite().expect("sqlite only");
    let mut out: Vec<String> = sqlx::query_as::<
        _,
        (i64, String, String, Option<String>, i64, String, i64),
    >(
        "SELECT id, title, customer, issued_on, total, updated_at, version FROM quotes ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .expect("quotes")
    .into_iter()
    .map(|row| format!("{row:?}"))
    .collect();
    out.extend(
        sqlx::query_as::<_, (i64, i64, i64, String, i64, i64)>(
            "SELECT id, quote_id, position, description, quantity, unit_price FROM quote_lines ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .expect("quote_lines")
        .into_iter()
        .map(|row| format!("{row:?}")),
    );
    out
}

fn field_errors(result: Result<impl std::fmt::Debug, BantoError>) -> Vec<(String, String)> {
    match result {
        Err(BantoError::Validation { field_errors }) => field_errors
            .into_iter()
            .map(|error| (error.field, error.message))
            .collect(),
        other => panic!("expected Validation, got {other:?}"),
    }
}

fn conflict_current(result: Result<impl std::fmt::Debug, BantoError>) -> Value {
    match result {
        Err(BantoError::Conflict { current, .. }) => current.expect("current"),
        other => panic!("expected Conflict, got {other:?}"),
    }
}

fn descriptions(quote: &Quote) -> Vec<&str> {
    quote
        .lines
        .iter()
        .map(|line| line.description.as_str())
        .collect()
}

// --- create / get -----------------------------------------------------------

#[tokio::test]
async fn create_saves_the_lines_in_the_sent_order_and_computes_the_total() {
    let svc = service().await;
    let created = seeded(&svc).await;
    assert_eq!(created.version, 1);
    assert_eq!(created.total, 4100);
    assert_eq!(descriptions(&created), ["部品 A", "送料", "梱包"]);
    assert_eq!(svc.get(created.id).await.expect("get"), created);
}

#[tokio::test]
async fn a_sent_total_and_a_sent_version_are_ignored_on_create() {
    let svc = service().await;
    let wire: QuoteInput = serde_json::from_value(json!({
        "title": "  見積  ",
        "customer": " B 社 ",
        "issuedOn": "2031-02-03",
        "total": 999_999,
        "version": 42,
        "lines": [{ "description": " 部品 ", "quantity": 2, "unitPrice": 30, "amount": 1 }],
    }))
    .expect("the wire shape");
    let created = svc.create(wire).await.expect("create");
    assert_eq!(
        (created.total, created.version, created.title.as_str()),
        (60, 1, "見積")
    );
    assert_eq!(created.customer, "B 社");
    assert_eq!(created.issued_on.as_deref(), Some("2031-02-03"));
    assert_eq!(created.lines[0].description, "部品");
}

/// The LEFT JOIN of `get` answers one row of NULLs for a quote without
/// lines; it must not be read as a line. The same for the save's answer and
/// a conflict's `current`.
#[tokio::test]
async fn a_quote_without_lines_reads_as_no_lines_and_total_zero_everywhere() {
    let svc = service().await;
    let created = svc
        .create(input("空の見積", None, LinesInput::Absent))
        .await
        .expect("create");
    assert_eq!((created.lines.len(), created.total), (0, 0));
    let read = svc.get(created.id).await.expect("get");
    assert_eq!(read, created);
    assert_eq!(serde_json::to_value(&read).unwrap()["lines"], json!([]));

    let updated = svc
        .update(created.id, input("空の見積 2", Some(1), LinesInput::Absent))
        .await
        .expect("update");
    assert_eq!(
        (updated.lines.len(), updated.total, updated.version),
        (0, 0, 2)
    );
    let updated = svc
        .update(created.id, input("空の見積 3", Some(2), rows(vec![])))
        .await
        .expect("update");
    assert_eq!(
        (updated.lines.len(), updated.total, updated.version),
        (0, 0, 3)
    );

    let current = conflict_current(
        svc.update(created.id, input("古い", Some(1), LinesInput::Absent))
            .await,
    );
    assert_eq!(current["lines"], json!([]));
    assert_eq!(current["total"], 0);
    assert_eq!(current["version"], 3);
    let current = conflict_current(svc.delete_returning_previous(created.id, Some(1)).await);
    assert_eq!(current["lines"], json!([]));
}

#[tokio::test]
async fn get_and_writes_of_a_missing_id_are_not_found() {
    let svc = service().await;
    assert!(matches!(svc.get(7).await, Err(BantoError::NotFound { .. })));
    assert!(matches!(
        svc.update(7, input("x", Some(1), LinesInput::Absent)).await,
        Err(BantoError::NotFound { .. })
    ));
    assert!(matches!(
        svc.delete_returning_previous(7, Some(1)).await,
        Err(BantoError::NotFound { .. })
    ));
}

// --- update: the lines ------------------------------------------------------

#[tokio::test]
async fn update_keeps_ids_inserts_deletes_and_reorders_as_sent() {
    let svc = service().await;
    let created = seeded(&svc).await;
    let (part, shipping, packing) = (&created.lines[0], &created.lines[1], &created.lines[2]);

    // 梱包 first, a new line, 部品 A with another quantity; 送料 is gone.
    let mut changed_part = kept_line(part);
    changed_part.quantity = Some(5);
    let (previous, updated) = svc
        .update_returning_previous(
            created.id,
            input(
                "A 社 12 月分",
                Some(1),
                rows(vec![
                    kept_line(packing),
                    new_line("値引き", 1, 0),
                    changed_part,
                ]),
            ),
        )
        .await
        .expect("update");
    assert_eq!(previous, created);
    assert_eq!(descriptions(&updated), ["梱包", "値引き", "部品 A"]);
    assert_eq!(updated.lines[0].id, packing.id);
    assert_eq!(updated.lines[2].id, part.id);
    assert!(![part.id, shipping.id, packing.id].contains(&updated.lines[1].id));
    assert_eq!(updated.total, 3 * 100 + 5 * 1500);
    assert_eq!(updated.version, 2);
    assert_eq!(svc.get(created.id).await.expect("get"), updated);
}

#[tokio::test]
async fn a_change_of_the_lines_alone_bumps_the_parent_version() {
    let svc = service().await;
    let created = seeded(&svc).await;
    let mut lines: Vec<QuoteLineInput> = created.lines.iter().map(kept_line).collect();
    lines.swap(0, 2);
    let updated = svc
        .update(created.id, input(&created.title, Some(1), rows(lines)))
        .await
        .expect("update");
    assert_eq!(updated.version, 2);
    assert_eq!(updated.total, created.total);
    assert_eq!(descriptions(&updated), ["梱包", "送料", "部品 A"]);
}

#[tokio::test]
async fn update_without_lines_leaves_them_and_an_empty_array_deletes_them_all() {
    let svc = service().await;
    let created = seeded(&svc).await;

    let updated = svc
        .update(
            created.id,
            input("題だけ変える", Some(1), LinesInput::Absent),
        )
        .await
        .expect("update");
    assert_eq!(updated.title, "題だけ変える");
    assert_eq!(updated.lines, created.lines);
    assert_eq!((updated.total, updated.version), (4100, 2));

    let emptied = svc
        .update(created.id, input("題だけ変える", Some(2), rows(vec![])))
        .await
        .expect("update");
    assert_eq!(
        (emptied.lines.len(), emptied.total, emptied.version),
        (0, 0, 3)
    );
    assert_eq!(dump(&svc).await.len(), 1, "only the parent row is left");
}

// --- refused requests change nothing ---------------------------------------

#[tokio::test]
async fn lines_null_is_refused_on_create_and_update_and_changes_nothing() {
    let svc = service().await;
    let created = seeded(&svc).await;
    let before = dump(&svc).await;

    let errors = field_errors(svc.create(input("新規", None, LinesInput::Null)).await);
    assert_eq!(
        errors,
        [("lines".to_string(), LINES_NULL_MESSAGE.to_string())]
    );
    let errors = field_errors(
        svc.update(created.id, input("変更", Some(1), LinesInput::Null))
            .await,
    );
    assert_eq!(
        errors,
        [("lines".to_string(), LINES_NULL_MESSAGE.to_string())]
    );
    assert_eq!(dump(&svc).await, before);
}

#[tokio::test]
async fn update_and_delete_without_a_version_are_refused_and_change_nothing() {
    let svc = service().await;
    let created = seeded(&svc).await;
    let before = dump(&svc).await;
    let expected = [("version".to_string(), VERSION_REQUIRED_MESSAGE.to_string())];

    // With and without `lines`.
    for lines in [
        LinesInput::Absent,
        rows(vec![]),
        rows(vec![new_line("x", 1, 1)]),
    ] {
        let errors = field_errors(svc.update(created.id, input("変更", None, lines)).await);
        assert_eq!(errors, expected);
    }
    let errors = field_errors(svc.delete_returning_previous(created.id, None).await);
    assert_eq!(errors, expected);
    // Checked before the row is looked up: a missing id answers the same.
    let errors = field_errors(svc.delete_returning_previous(999, None).await);
    assert_eq!(errors, expected);
    assert_eq!(dump(&svc).await, before);
}

#[tokio::test]
async fn a_stale_version_conflicts_with_the_quote_and_its_lines_and_changes_nothing() {
    let svc = service().await;
    let created = seeded(&svc).await;
    let before = dump(&svc).await;

    for stale in [0, -1, 2, i64::MAX] {
        let current = conflict_current(
            svc.update(created.id, input("古い", Some(stale), rows(vec![])))
                .await,
        );
        assert_eq!(current, serde_json::to_value(&created).unwrap());
        assert_eq!(current["lines"].as_array().unwrap().len(), 3);
        let current =
            conflict_current(svc.delete_returning_previous(created.id, Some(stale)).await);
        assert_eq!(current, serde_json::to_value(&created).unwrap());
    }
    assert_eq!(dump(&svc).await, before);
}

#[tokio::test]
async fn a_line_id_of_another_quote_a_missing_one_or_a_repeated_one_is_refused_the_same_way() {
    let svc = service().await;
    let mine = seeded(&svc).await;
    let other = seeded(&svc).await;
    let before = dump(&svc).await;
    let expected = [("lines".to_string(), LINE_ID_MESSAGE.to_string())];

    let foreign = kept_line(&other.lines[0]);
    let mut nowhere = new_line("無い行", 1, 1);
    nowhere.id = Some(9_999);
    let cases = [
        vec![kept_line(&mine.lines[0]), foreign],
        vec![nowhere, kept_line(&mine.lines[1])],
        vec![kept_line(&mine.lines[0]), kept_line(&mine.lines[0])],
    ];
    for lines in cases {
        // A header change and other valid line changes ride along; none lands.
        let errors = field_errors(
            svc.update(mine.id, input("変えた題", Some(1), rows(lines)))
                .await,
        );
        assert_eq!(errors, expected);
    }
    // A new quote has no line yet, so it can name none.
    let errors = field_errors(
        svc.create(input("新規", None, rows(vec![kept_line(&mine.lines[0])])))
            .await,
    );
    assert_eq!(errors, expected);
    assert_eq!(dump(&svc).await, before);
}

#[tokio::test]
async fn invalid_values_are_named_by_the_sent_index_and_change_nothing() {
    let svc = service().await;
    let created = seeded(&svc).await;
    let before = dump(&svc).await;

    let mut lines: Vec<QuoteLineInput> = created.lines.iter().map(kept_line).collect();
    lines[1].quantity = Some(10_000);
    lines[2].unit_price = Some(-1);
    lines.push(new_line("   ", 0, 10_000_000));
    lines.push(QuoteLineInput {
        id: None,
        description: "あ".repeat(81),
        quantity: None,
        unit_price: Some(0),
    });
    let mut bad = input("  ", Some(1), rows(lines));
    bad.customer = "c".repeat(81);
    bad.issued_on = Some("2031-02-30".to_string());
    let errors = field_errors(svc.update(created.id, bad).await);
    let fields: Vec<(&str, &str)> = errors
        .iter()
        .map(|(field, message)| (field.as_str(), message.as_str()))
        .collect();
    assert_eq!(
        fields,
        [
            ("title", "必須項目です"),
            ("customer", "80文字以内で入力してください"),
            ("issuedOn", "日付は YYYY-MM-DD の形で入力してください"),
            ("lines.1.quantity", "9999以下で入力してください"),
            ("lines.2.unitPrice", "0以上で入力してください"),
            ("lines.3.description", "必須項目です"),
            ("lines.3.unitPrice", "9999999以下で入力してください"),
            ("lines.4.description", "80文字以内で入力してください"),
            ("lines.4.quantity", "必須項目です"),
        ]
    );
    assert_eq!(dump(&svc).await, before);
}

#[tokio::test]
async fn the_bounds_themselves_are_accepted_and_one_line_too_many_is_refused() {
    let svc = service().await;
    let full: Vec<QuoteLineInput> = (0..MAX_LINES)
        .map(|_| new_line(&"あ".repeat(80), MAX_QUANTITY, MAX_UNIT_PRICE))
        .collect();
    let created = svc
        .create(input(&"題".repeat(80), None, rows(full.clone())))
        .await
        .expect("200 lines at the bounds");
    assert_eq!(created.lines.len(), MAX_LINES);
    assert_eq!(created.total, 200 * 9_999 * 9_999_999);
    let before = dump(&svc).await;

    let mut over = full;
    over.push(new_line("201 行目", 1, 1));
    let errors = field_errors(
        svc.update(created.id, input("変えた題", Some(1), rows(over.clone())))
            .await,
    );
    assert_eq!(
        errors,
        [(
            "lines".to_string(),
            "明細は200行以内で入力してください".to_string()
        )]
    );
    let errors = field_errors(svc.create(input("新規", None, rows(over))).await);
    assert_eq!(errors[0].0, "lines");
    assert_eq!(dump(&svc).await, before);
}

/// A failure in the MIDDLE of the transaction - after the lines to drop were
/// deleted and the kept ones rewritten - rolls all of it back.
#[tokio::test]
async fn a_failing_line_insert_rolls_back_the_parent_the_lines_and_the_total() {
    let svc = service().await;
    let created = seeded(&svc).await;
    let pool = svc.db.as_sqlite().expect("sqlite only");
    sqlx::query(
        "CREATE TRIGGER quote_lines_refuse_boom BEFORE INSERT ON quote_lines \
         WHEN NEW.description = 'boom' BEGIN SELECT RAISE(ABORT, 'boom'); END",
    )
    .execute(pool)
    .await
    .expect("trigger");
    let before = dump(&svc).await;

    let mut kept = kept_line(&created.lines[2]);
    kept.quantity = Some(9);
    let result = svc
        .update(
            created.id,
            input(
                "変えた題",
                Some(1),
                rows(vec![kept, new_line("入る行", 1, 1), new_line("boom", 1, 1)]),
            ),
        )
        .await;
    assert!(matches!(result, Err(BantoError::Storage(_))), "{result:?}");
    assert_eq!(dump(&svc).await, before);
    assert_eq!(svc.get(created.id).await.expect("get"), created);

    let result = svc
        .create(input("新規", None, rows(vec![new_line("boom", 1, 1)])))
        .await;
    assert!(matches!(result, Err(BantoError::Storage(_))), "{result:?}");
    assert_eq!(dump(&svc).await, before, "no parent without its lines");
}

// --- delete -----------------------------------------------------------------

#[tokio::test]
async fn delete_removes_the_lines_with_the_parent_and_returns_what_was_removed() {
    let svc = service().await;
    let doomed = seeded(&svc).await;
    let stays = seeded(&svc).await;

    let removed = svc
        .delete_returning_previous(doomed.id, Some(1))
        .await
        .expect("delete");
    assert_eq!(removed, doomed);
    assert!(matches!(
        svc.get(doomed.id).await,
        Err(BantoError::NotFound { .. })
    ));
    // The other quote and its three lines are all that is left.
    assert_eq!(dump(&svc).await.len(), 1 + 3);
    assert_eq!(svc.get(stays.id).await.expect("get"), stays);
}

// --- list / events / wire ---------------------------------------------------

#[tokio::test]
async fn list_returns_the_parents_without_lines_and_sorts_by_total() {
    let svc = service().await;
    seeded(&svc).await;
    svc.create(input("小さい見積", None, rows(vec![new_line("x", 1, 10)])))
        .await
        .expect("create");

    let listed = svc
        .list(ListParams {
            sort: vec![SortState {
                field: "total".to_string(),
                direction: SortDirection::Asc,
            }],
            ..ListParams::default()
        })
        .await
        .expect("list");
    assert_eq!(listed.total_count, 2);
    let totals: Vec<i64> = listed.rows.iter().map(|row| row.total).collect();
    assert_eq!(totals, [10, 4100]);
    let wire = serde_json::to_value(&listed.rows[0]).unwrap();
    assert!(wire.get("lines").is_none(), "{wire}");

    let found = svc
        .list(ListParams {
            search: Some("小さい".to_string()),
            ..ListParams::default()
        })
        .await
        .expect("list");
    assert_eq!(found.total_count, 1);
}

#[tokio::test]
async fn each_successful_write_emits_one_event_and_a_refused_one_none() {
    let (tx, mut rx) = tokio::sync::broadcast::channel(16);
    let svc = service().await.with_events(tx);
    let created = seeded(&svc).await;
    svc.update(created.id, input("変更", Some(1), LinesInput::Absent))
        .await
        .expect("update");
    assert!(svc
        .update(created.id, input("古い", Some(1), LinesInput::Absent))
        .await
        .is_err());
    assert!(svc
        .update(created.id, input("版なし", None, LinesInput::Absent))
        .await
        .is_err());
    assert!(svc
        .delete_returning_previous(created.id, None)
        .await
        .is_err());
    svc.delete_returning_previous(created.id, Some(2))
        .await
        .expect("delete");
    for _ in 0..3 {
        match rx.try_recv().expect("an event per write") {
            ServerEvent::ResourceChanged { resource } => assert_eq!(resource, "quotes"),
            other => panic!("expected ResourceChanged, got {other:?}"),
        }
    }
    assert!(rx.try_recv().is_err(), "a refused write emits nothing");
}

#[test]
fn the_wire_tells_absent_lines_from_null_and_takes_an_emptied_number() {
    let parse = |value: Value| serde_json::from_value::<QuoteInput>(value).expect("input");
    assert_eq!(parse(json!({ "title": "t" })).lines, LinesInput::Absent);
    assert_eq!(
        parse(json!({ "title": "t", "lines": null })).lines,
        LinesInput::Null
    );
    assert_eq!(
        parse(json!({ "title": "t", "lines": [] })).lines,
        LinesInput::Rows(vec![])
    );
    let parsed = parse(json!({
        "title": "t",
        "version": null,
        "lines": [{ "id": null, "description": "d", "quantity": "", "unitPrice": null }],
    }));
    assert_eq!(parsed.version, None);
    assert_eq!(
        parsed.lines,
        LinesInput::Rows(vec![QuoteLineInput {
            id: None,
            description: "d".to_string(),
            quantity: None,
            unit_price: None,
        }])
    );
    // Not an integer, not an array: the request cannot be read at all.
    for bad in [
        json!({ "title": "t", "lines": [{ "description": "d", "quantity": 1.5, "unitPrice": 1 }] }),
        json!({ "title": "t", "lines": [{ "description": "d", "quantity": 1, "unitPrice": 1.5 }] }),
        json!({ "title": "t", "lines": [{ "description": "d", "quantity": "abc", "unitPrice": 1 }] }),
        json!({ "title": "t", "lines": {} }),
        json!({ "title": "t", "version": "1" }),
    ] {
        assert!(serde_json::from_value::<QuoteInput>(bad).is_err());
    }
}

// --- audit details ----------------------------------------------------------

fn changes_of(detail: &Value) -> Vec<(String, Value, Value)> {
    detail["changes"]
        .as_array()
        .expect("changes")
        .iter()
        .map(|change| {
            (
                change["field"].as_str().expect("field").to_string(),
                change["before"].clone(),
                change["after"].clone(),
            )
        })
        .collect()
}

#[tokio::test]
async fn the_update_detail_lists_header_and_line_changes_by_line_id() {
    let svc = service().await;
    let created = seeded(&svc).await;
    let (part, shipping, packing) = (&created.lines[0], &created.lines[1], &created.lines[2]);
    let mut changed_part = kept_line(part);
    changed_part.quantity = Some(5);
    // 送料 removed, 部品 A changed, 値引き added at the end, 梱包 moves up.
    let (previous, updated) = svc
        .update_returning_previous(
            created.id,
            input(
                "A 社 1 月分",
                Some(1),
                rows(vec![
                    changed_part,
                    kept_line(packing),
                    new_line("値引き", 1, 0),
                ]),
            ),
        )
        .await
        .expect("update");
    let added = &updated.lines[2];
    let detail = quote_update_detail(&previous, &updated);
    assert_eq!(detail["name"], "A 社 1 月分");
    assert!(detail.get("changesTruncated").is_none());

    let mut expected = vec![
        (
            "title".to_string(),
            json!("A 社 12 月分"),
            json!("A 社 1 月分"),
        ),
        ("total".to_string(), json!(4100), json!(7800)),
        (format!("/lines/{}/quantity", part.id), json!(2), json!(5)),
        (
            format!("/lines/{}", shipping.id),
            json!({ "position": 1, "description": "送料", "quantity": 1, "unitPrice": 800 }),
            Value::Null,
        ),
        (
            format!("/lines/{}/position", packing.id),
            json!(2),
            json!(1),
        ),
        (
            format!("/lines/{}", added.id),
            Value::Null,
            json!({ "position": 2, "description": "値引き", "quantity": 1, "unitPrice": 0 }),
        ),
    ];
    let mut actual = changes_of(&detail);
    // The header entries come first; the line entries follow by path.
    assert_eq!(actual[..2], expected[..2]);
    actual.sort_by(|a, b| a.0.cmp(&b.0));
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(actual, expected);

    // A save that changed nothing but the stamp records no change.
    let (previous, same) = svc
        .update_returning_previous(
            created.id,
            input("A 社 1 月分", Some(2), LinesInput::Absent),
        )
        .await
        .expect("update");
    assert_eq!(quote_update_detail(&previous, &same)["changes"], json!([]));
}

#[tokio::test]
async fn create_and_delete_details_carry_the_header_and_every_line_as_a_whole() {
    let svc = service().await;
    let created = seeded(&svc).await;
    let whole = |line: &QuoteLine, position: usize| {
        json!({
            "position": position,
            "description": line.description,
            "quantity": line.quantity,
            "unitPrice": line.unit_price,
        })
    };

    let create = changes_of(&quote_create_detail(&created));
    assert_eq!(create.len(), 3 + 3, "{create:?}");
    assert_eq!(create[0], ("customer".to_string(), Value::Null, json!("")));
    assert_eq!(
        create[1],
        ("title".to_string(), Value::Null, json!("A 社 12 月分"))
    );
    assert_eq!(create[2], ("total".to_string(), Value::Null, json!(4100)));
    for (position, line) in created.lines.iter().enumerate() {
        let entry = (
            format!("/lines/{}", line.id),
            Value::Null,
            whole(line, position),
        );
        assert!(create.contains(&entry), "{entry:?} in {create:?}");
    }

    let delete = changes_of(&quote_delete_detail(&created));
    assert_eq!(delete.len(), 3 + 3);
    for (position, line) in created.lines.iter().enumerate() {
        let entry = (
            format!("/lines/{}", line.id),
            whole(line, position),
            Value::Null,
        );
        assert!(delete.contains(&entry), "{entry:?} in {delete:?}");
    }
}

fn many_lines(count: usize, description: &str) -> Vec<QuoteLine> {
    (0..count)
        .map(|index| QuoteLine {
            id: index as i64 + 1,
            description: description.to_string(),
            quantity: 1,
            unit_price: 1,
        })
        .collect()
}

fn quote_with(lines: Vec<QuoteLine>) -> Quote {
    Quote {
        id: 1,
        title: "題".repeat(80),
        customer: "客".repeat(80),
        issued_on: Some("2031-02-03".to_string()),
        total: lines.len() as i64,
        updated_at: "2031-02-03".to_string(),
        version: 1,
        lines,
    }
}

/// The bounds hold for the FINAL `changes` (header + lines), not for the
/// lines' part alone: 100 entries and 32 KiB as JSON text.
#[test]
fn the_whole_changes_array_stays_within_the_audit_bounds() {
    use banto_admin_services::audit::diff::{MAX_PATH_CHANGES, MAX_PATH_CHANGES_BYTES};
    let header_fields = ["customer", "issuedOn", "title", "total"];
    let assert_bounded = |detail: &Value, truncated: bool| {
        let changes = detail["changes"].as_array().expect("changes");
        assert!(
            changes.len() <= MAX_PATH_CHANGES,
            "{} entries",
            changes.len()
        );
        let bytes = serde_json::to_string(changes).unwrap().len();
        assert!(bytes <= MAX_PATH_CHANGES_BYTES, "{bytes} bytes");
        // The header is never what gets dropped.
        for (index, field) in header_fields.iter().enumerate() {
            assert_eq!(changes[index]["field"], *field);
        }
        assert_eq!(
            detail.get("changesTruncated"),
            truncated.then_some(&json!(true)),
            "{} entries, {bytes} bytes",
            changes.len()
        );
        (changes.len(), bytes)
    };

    // Short lines: the entry count is the limit. 96 lines + 4 header entries
    // are exactly 100; one more line no longer fits.
    let fits = quote_with(many_lines(96, "a"));
    let (count, _) = assert_bounded(&quote_create_detail(&fits), false);
    assert_eq!(count, 100);
    let (count, _) = assert_bounded(&quote_delete_detail(&fits), false);
    assert_eq!(count, 100);
    let over = quote_with(many_lines(97, "a"));
    let (count, _) = assert_bounded(&quote_create_detail(&over), true);
    assert_eq!(count, 100, "the header's 4 + 96 of the 97 lines");
    let (count, _) = assert_bounded(&quote_delete_detail(&over), true);
    assert_eq!(count, 100);

    // Long lines (80 three-byte characters each): the size is the limit,
    // well before 100 entries, for added and for removed lines alike.
    let long = quote_with(many_lines(MAX_LINES, &"あ".repeat(80)));
    for detail in [quote_create_detail(&long), quote_delete_detail(&long)] {
        let (count, bytes) = assert_bounded(&detail, true);
        assert!(count < 100, "{count}");
        assert!(
            bytes > MAX_PATH_CHANGES_BYTES - 512,
            "{bytes}: filled up to the bound"
        );
    }

    // An update that changes every line and the header.
    let mut after = long.clone();
    after.title = "新しい題".to_string();
    after.total += 1;
    for line in &mut after.lines {
        line.description = "い".repeat(80);
        line.quantity = 2;
    }
    let detail = quote_update_detail(&long, &after);
    let changes = detail["changes"].as_array().unwrap();
    assert_eq!(changes[0]["field"], "title");
    assert_eq!(changes[1]["field"], "total");
    assert!(changes.len() <= MAX_PATH_CHANGES);
    assert!(serde_json::to_string(changes).unwrap().len() <= MAX_PATH_CHANGES_BYTES);
    assert_eq!(detail["changesTruncated"], true);
}

// --- one point in time ------------------------------------------------------

/// While another connection keeps saving, `get` always answers the parent and
/// the lines of ONE save. Every save writes lines that name the version it
/// produces, so a parent of one version paired with the lines of another
/// (what two separate reads could return) shows. On a file database: the
/// in-memory one has a single connection, where nothing can interleave.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn get_never_pairs_a_parent_with_the_lines_of_another_version() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = crate::db::init_db(dir.path().join("quotes.sqlite3"))
        .await
        .expect("init_db");
    let svc = QuotesService::new(db);
    let lines_for = |version: i64| -> LinesInput {
        rows(
            (0..=(version % 5))
                .map(|_| new_line(&format!("v{version}"), version, 3))
                .collect(),
        )
    };
    let created = svc
        .create(input("同時", None, lines_for(1)))
        .await
        .expect("create");
    let id = created.id;

    const SAVES: i64 = 150;
    let writer = {
        let svc = svc.clone();
        tokio::spawn(async move {
            for version in 1..=SAVES {
                svc.update(id, input("同時", Some(version), lines_for(version + 1)))
                    .await
                    .expect("save");
            }
        })
    };
    let mut reads = 0;
    let mut versions_seen = std::collections::BTreeSet::new();
    loop {
        let finished = writer.is_finished();
        let quote = svc.get(id).await.expect("get");
        let name = format!("v{}", quote.version);
        assert_eq!(quote.lines.len() as i64, quote.version % 5 + 1, "{quote:?}");
        assert!(
            quote.lines.iter().all(|line| line.description == name),
            "{quote:?}"
        );
        let sum: i64 = quote.lines.iter().map(|l| l.quantity * l.unit_price).sum();
        assert_eq!(quote.total, sum, "{quote:?}");
        versions_seen.insert(quote.version);
        reads += 1;
        if finished {
            assert_eq!(quote.version, SAVES + 1);
            break;
        }
    }
    writer.await.expect("writer");
    assert!(
        reads > 1 && versions_seen.len() > 1,
        "{reads} reads, {versions_seen:?}"
    );

    // Two saves that carry the same version: one wins, the other conflicts
    // with what the winner wrote.
    let version = SAVES + 1;
    let (first, second) = tokio::join!(
        svc.update(id, input("一方", Some(version), lines_for(version + 1))),
        svc.update(id, input("他方", Some(version), lines_for(version + 1))),
    );
    let (won, lost) = match (first, second) {
        (Ok(won), lost @ Err(_)) | (lost @ Err(_), Ok(won)) => (won, lost),
        other => panic!("exactly one must win: {other:?}"),
    };
    assert_eq!(conflict_current(lost), serde_json::to_value(&won).unwrap());
}

/// #1357: `title` and `customer` are folded, in the quick search and in
/// `contains` / `startsWith`.
#[tokio::test]
async fn the_title_and_the_customer_are_searched_with_kana_and_width_folded() {
    let svc = service().await;
    for (title, customer) in [
        ("ｱﾌﾞﾗ 見積", "Ａ１商事"),
        ("あぶら 見積", "a1工業"),
        ("Tea", "Coffee"),
    ] {
        svc.create(QuoteInput {
            customer: customer.to_string(),
            ..input(title, None, rows(vec![new_line("x", 1, 1)]))
        })
        .await
        .expect("create");
    }
    let params = |field: Option<(&str, FilterOp)>, term: &str| match field {
        None => ListParams {
            search: Some(term.to_string()),
            ..Default::default()
        },
        Some((field, op)) => ListParams {
            filters: vec![FilterState {
                field: field.to_string(),
                op,
                value: json!(term),
            }],
            ..Default::default()
        },
    };
    for (field, term) in [
        (None, "アブラ"),
        (None, "a1"),
        (Some(("title", FilterOp::Contains)), "アブラ"),
        (Some(("title", FilterOp::StartsWith)), "ｱﾌﾞﾗ"),
        (Some(("customer", FilterOp::Contains)), "Ａ１"),
        (Some(("customer", FilterOp::StartsWith)), "a1"),
    ] {
        let found = svc.list(params(field, term)).await.expect("list");
        assert_eq!(found.total_count, 2, "{field:?} {term}");
        assert_eq!(found.rows.len(), 2, "{field:?} {term}");
    }
}
