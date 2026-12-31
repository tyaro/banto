//! `quotes` resource service (Issue #1360): the line-items sample - a parent
//! (`quotes`) and its children (`quote_lines`) saved together. Called by the
//! REST routes (`rest/quotes.rs`) and the Tauri commands (`src-tauri`) alike.
//! It knows nothing of axum, tauri, roles or the audit log (conventions
//! section 2): the wiring layers add those.
//!
//! The rules of the sample, which a copy for another parent/child pair should
//! keep:
//!
//! - **One save carries the whole document.** `create` / `update` take the
//!   header fields plus `lines`, and the stored lines become that array: a
//!   line with an `id` is updated, one without is inserted, a stored line
//!   that is not in the array is deleted. The array order is the order
//!   (`position`). An update WITHOUT `lines` leaves the lines and `total`
//!   alone (a list cell edit sends the header only); `lines: []` deletes them
//!   all; `lines: null` is refused, so a client bug cannot be read as either.
//! - **The line ids are checked.** An `id` that is not a line of this quote
//!   (another quote's, or none at all) or that appears twice is a
//!   `Validation` with one message - never an insert in disguise, and never
//!   an answer to "does that line exist elsewhere".
//! - **Only the parent has a version, and it is required.** Every save bumps
//!   it, a save of the lines alone included. `update` and `delete` refuse a
//!   request without `version` (`Validation`): unlike `items`, there is no
//!   last-write-wins, because an overwrite would silently drop somebody
//!   else's lines. A different stored version is `Conflict`, whose `current`
//!   is the quote WITH its lines.
//! - **One transaction, one point in time.** The parent is locked first
//!   (SQLite `BEGIN IMMEDIATE`, PostgreSQL `FOR UPDATE`), the lines are read
//!   after that, and everything that is returned (the saved quote, the
//!   conflict's `current`, the deleted quote) was read inside that
//!   transaction. [`QuotesService::get`] reads the parent and its lines with
//!   ONE statement, so its answer is one version too.
//! - **`total` is the server's.** It is recomputed from the lines on every
//!   save that carries them; a `total` in the request is ignored.
//! - **Integers only** (quantity, unit price, total).

use banto_core::{BantoError, FieldError, ListParams, ListResult};
use banto_server::ServerEvent;
use banto_storage::{ColumnMap, Db};
use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Sqlite};
use tokio::sync::broadcast;

/// A row of the `quotes` table without its lines: what the list returns
/// (camelCase on the wire).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct QuoteSummary {
    pub id: i64,
    pub title: String,
    pub customer: String,
    pub issued_on: Option<String>,
    /// Sum of `quantity * unit_price` of the lines, as of the last save.
    pub total: i64,
    pub updated_at: String,
    /// Row version for optimistic locking: 1 on create, +1 on every save.
    pub version: i64,
}

/// One line of a quote. Its place in [`Quote::lines`] is its order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteLine {
    pub id: i64,
    pub description: String,
    pub quantity: i64,
    pub unit_price: i64,
}

/// A quote with its lines (in order): what `get`, `create` and `update`
/// return, and the `current` of a conflict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    pub id: i64,
    pub title: String,
    pub customer: String,
    pub issued_on: Option<String>,
    pub total: i64,
    pub updated_at: String,
    pub version: i64,
    pub lines: Vec<QuoteLine>,
}

/// A stored line with its `position` (the service's own view of a row).
#[derive(Debug, Clone, sqlx::FromRow)]
struct StoredLine {
    id: i64,
    position: i64,
    description: String,
    quantity: i64,
    unit_price: i64,
}

/// One row of [`SELECT_WITH_LINES`]: the quote, and one of its lines (all
/// `None` for a quote without lines - the LEFT JOIN's single row).
#[derive(sqlx::FromRow)]
struct JoinedRow {
    id: i64,
    title: String,
    customer: String,
    issued_on: Option<String>,
    total: i64,
    updated_at: String,
    version: i64,
    line_id: Option<i64>,
    line_description: Option<String>,
    line_quantity: Option<i64>,
    line_unit_price: Option<i64>,
}

fn quote_of(header: QuoteSummary, lines: &[StoredLine]) -> Quote {
    Quote {
        id: header.id,
        title: header.title,
        customer: header.customer,
        issued_on: header.issued_on,
        total: header.total,
        updated_at: header.updated_at,
        version: header.version,
        lines: lines
            .iter()
            .map(|line| QuoteLine {
                id: line.id,
                description: line.description.clone(),
                quantity: line.quantity,
                unit_price: line.unit_price,
            })
            .collect(),
    }
}

/// The rows of [`SELECT_WITH_LINES`] (already in line order) as one quote;
/// `None` when there is no row, i.e. no such quote.
fn quote_of_joined(rows: Vec<JoinedRow>) -> Option<Quote> {
    let mut quote: Option<Quote> = None;
    for row in rows {
        let line = match (
            row.line_id,
            row.line_description,
            row.line_quantity,
            row.line_unit_price,
        ) {
            (Some(id), Some(description), Some(quantity), Some(unit_price)) => Some(QuoteLine {
                id,
                description,
                quantity,
                unit_price,
            }),
            _ => None,
        };
        let quote = quote.get_or_insert_with(|| Quote {
            id: row.id,
            title: row.title,
            customer: row.customer,
            issued_on: row.issued_on,
            total: row.total,
            updated_at: row.updated_at,
            version: row.version,
            lines: Vec::new(),
        });
        quote.lines.extend(line);
    }
    quote
}

// --- audit details ----------------------------------------------------------

/// The header values the audit log may record (conventions section 6). There
/// is no secret column. `issuedOn` is left out while it is empty, so an
/// unset date is not a change.
fn quote_audit_fields(quote: &Quote) -> serde_json::Value {
    let mut fields = serde_json::json!({
        "title": quote.title,
        "customer": quote.customer,
        "total": quote.total,
    });
    if let Some(issued_on) = &quote.issued_on {
        fields["issuedOn"] = serde_json::json!(issued_on);
    }
    fields
}

/// The lines as `{ "lines": { "<id>": { position, description, quantity,
/// unitPrice } } }`. Keyed by id, not an array: the path diff treats an array
/// as one value, and a per-id object makes it say which line changed
/// (`/lines/12/quantity`), was added or removed (`/lines/15`, the whole line)
/// or moved (`/lines/12/position`).
fn lines_by_id(lines: &[QuoteLine]) -> serde_json::Value {
    let map: serde_json::Map<String, serde_json::Value> = lines
        .iter()
        .enumerate()
        .map(|(position, line)| {
            (
                line.id.to_string(),
                serde_json::json!({
                    "position": position,
                    "description": line.description,
                    "quantity": line.quantity,
                    "unitPrice": line.unit_price,
                }),
            )
        })
        .collect();
    serde_json::json!({ "lines": map })
}

/// One audit `detail` for a save: `{ name, changes: [{ field, before, after
/// }], changesTruncated? }`. `changes` is the header's changes followed by
/// the lines' changes, and the WHOLE array stays within the audit bounds
/// (`MAX_PATH_CHANGES` entries, `MAX_PATH_CHANGES_BYTES` as JSON text): the
/// header entries come first and are always kept (at most four short ones),
/// then line entries are added while both bounds hold. Whatever does not fit
/// is dropped and `changesTruncated: true` says so.
fn quote_detail(
    name: &str,
    header_before: &serde_json::Value,
    header_after: &serde_json::Value,
    lines_before: &[QuoteLine],
    lines_after: &[QuoteLine],
) -> serde_json::Value {
    use banto_admin_services::audit::diff;
    let mut changes = diff::diff_changes(header_before, header_after, &[], &[]);
    let lines =
        diff::diff_paths_clipped(&lines_by_id(lines_before), &lines_by_id(lines_after), &[]);
    let mut truncated = lines.truncated;
    // The array's own brackets, each entry, and the commas between them.
    let mut used = 2
        + changes
            .iter()
            .map(|change| change.to_string().len())
            .sum::<usize>()
        + changes.len().saturating_sub(1);
    for change in lines.changes {
        let size = change.to_string().len() + usize::from(!changes.is_empty());
        if changes.len() >= diff::MAX_PATH_CHANGES || used + size > diff::MAX_PATH_CHANGES_BYTES {
            truncated = true;
            break;
        }
        used += size;
        changes.push(change);
    }
    let mut detail = serde_json::json!({ "name": name, "changes": changes });
    if truncated {
        detail["changesTruncated"] = serde_json::json!(true);
    }
    detail
}

/// `detail` of an `update` audit record. Both wirings call this, so REST and
/// Tauri record the same shape (conventions section 1).
pub fn quote_update_detail(before: &Quote, after: &Quote) -> serde_json::Value {
    quote_detail(
        &after.title,
        &quote_audit_fields(before),
        &quote_audit_fields(after),
        &before.lines,
        &after.lines,
    )
}

/// `detail` of a `create` audit record: the new values as changes from nothing.
pub fn quote_create_detail(quote: &Quote) -> serde_json::Value {
    quote_detail(
        &quote.title,
        &serde_json::json!({}),
        &quote_audit_fields(quote),
        &[],
        &quote.lines,
    )
}

/// `detail` of a `delete` audit record: the removed values as changes to nothing.
pub fn quote_delete_detail(quote: &Quote) -> serde_json::Value {
    quote_detail(
        &quote.title,
        &quote_audit_fields(quote),
        &serde_json::json!({}),
        &quote.lines,
        &[],
    )
}

// --- input ------------------------------------------------------------------

/// `lines` of a [`QuoteInput`], telling "not sent" from `null`.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum LinesInput {
    /// The key is not in the request. Create: no lines. Update: the stored
    /// lines and `total` stay as they are.
    #[default]
    Absent,
    /// `"lines": null`: refused (`Validation` on `lines`). It is neither
    /// "leave them" nor "delete them all".
    Null,
    /// The whole set of lines, in order. An empty array deletes them all.
    Rows(Vec<QuoteLineInput>),
}

impl<'de> Deserialize<'de> for LinesInput {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(Option::<Vec<QuoteLineInput>>::deserialize(deserializer)?
            .map_or(LinesInput::Null, LinesInput::Rows))
    }
}

/// One line of a save. `id`: the stored line to update; absent / `null`: a
/// new line. `quantity` / `unit_price` are `None` for an emptied input (`null`
/// or `""`), which is a `Validation` on that line's field rather than a
/// request that cannot be read. Anything else that is not an integer (`1.5`,
/// `"abc"`) IS a request that cannot be read, like a wrong type in `items`:
/// it is refused while decoding (REST `422` with axum's text, Tauri an
/// argument error) with no field error, so a form checks for integers itself.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteLineInput {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub description: String,
    #[serde(default, deserialize_with = "optional_integer")]
    pub quantity: Option<i64>,
    #[serde(default, deserialize_with = "optional_integer")]
    pub unit_price: Option<i64>,
}

/// Create/update payload. Field names match the frontend schema, so a
/// `BantoError::Validation` lands on the right input; a line's error is named
/// `lines.<index in the sent array>.<field>`.
///
/// `version`: the [`Quote::version`] the client last read. `update` requires
/// it (absent / `null` is a `Validation` on `version`); `create` ignores it.
/// Unknown keys - a sent `total` among them - are ignored.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteInput {
    pub title: String,
    #[serde(default)]
    pub customer: String,
    #[serde(default)]
    pub issued_on: Option<String>,
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub lines: LinesInput,
}

/// An optional integer as a form sends it: a number, `null`, or `""` (an
/// emptied input).
fn optional_integer<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;
    match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(text) if text.trim().is_empty() => Ok(None),
        serde_json::Value::Number(number) => number
            .as_i64()
            .map(Some)
            .ok_or_else(|| D::Error::custom("整数で入力してください")),
        _ => Err(D::Error::custom("整数で入力してください")),
    }
}

/// In UTF-16 code units, as the form counts (`String.length`).
const MAX_TITLE_LEN: usize = 80;
const MAX_CUSTOMER_LEN: usize = 80;
const MAX_DESCRIPTION_LEN: usize = 80;
const MIN_QUANTITY: i64 = 0;
const MAX_QUANTITY: i64 = 9_999;
const MIN_UNIT_PRICE: i64 = 0;
const MAX_UNIT_PRICE: i64 = 9_999_999;
/// The most lines one quote holds. With the bounds above the total is at
/// most about 2 * 10^13: inside `i64` and inside JavaScript's exact integers.
pub const MAX_LINES: usize = 200;

/// Lines per multi-row statement. SQLite builds before 3.32 take at most 999
/// bound values in one statement; 100 lines of 5 values stay well below it.
const LINE_CHUNK: usize = 100;

fn required_message() -> String {
    "必須項目です".to_string()
}

fn min_message(min: i64) -> String {
    format!("{min}以上で入力してください")
}

fn max_message(max: i64) -> String {
    format!("{max}以下で入力してください")
}

fn max_length_message(max: usize) -> String {
    format!("{max}文字以内で入力してください")
}

fn date_message() -> String {
    "日付は YYYY-MM-DD の形で入力してください".to_string()
}

/// The one message for every line id that cannot be used: another quote's
/// line, a line that does not exist, or the same id twice. One text, on
/// `lines`, so the answer never says which of them it was.
const LINE_ID_MESSAGE: &str =
    "明細の行の指定が正しくありません。読み込み直してからやり直してください";

/// `lines: null` (see [`LinesInput::Null`]).
const LINES_NULL_MESSAGE: &str = "明細は配列で指定してください（null は指定できません）";

/// An update or a delete without `version`.
const VERSION_REQUIRED_MESSAGE: &str =
    "版（version）が必要です。読み込み直してからやり直してください";

fn line_id_error() -> BantoError {
    BantoError::Validation {
        field_errors: vec![FieldError {
            field: "lines".to_string(),
            message: LINE_ID_MESSAGE.to_string(),
        }],
    }
}

fn version_required_error() -> FieldError {
    FieldError {
        field: "version".to_string(),
        message: VERSION_REQUIRED_MESSAGE.to_string(),
    }
}

fn check_text(
    errors: &mut Vec<FieldError>,
    field: String,
    value: &str,
    required: bool,
    max: usize,
) {
    let trimmed = value.trim();
    if required && trimmed.is_empty() {
        errors.push(FieldError {
            field,
            message: required_message(),
        });
    } else if trimmed.encode_utf16().count() > max {
        errors.push(FieldError {
            field,
            message: max_length_message(max),
        });
    }
}

fn check_integer(
    errors: &mut Vec<FieldError>,
    field: String,
    value: Option<i64>,
    min: i64,
    max: i64,
) {
    let message = match value {
        None => required_message(),
        Some(value) if value < min => min_message(min),
        Some(value) if value > max => max_message(max),
        Some(_) => return,
    };
    errors.push(FieldError { field, message });
}

/// Validate the whole input before any SQL runs. Returns every violation,
/// not just the first. `updating`: an update needs `version`, and may name
/// stored lines by `id` (which lines exist is checked later, under the
/// lock); a create may not name any.
fn validate_input(input: &QuoteInput, updating: bool) -> Result<(), BantoError> {
    let mut errors: Vec<FieldError> = Vec::new();
    check_text(
        &mut errors,
        "title".to_string(),
        &input.title,
        true,
        MAX_TITLE_LEN,
    );
    check_text(
        &mut errors,
        "customer".to_string(),
        &input.customer,
        false,
        MAX_CUSTOMER_LEN,
    );
    if let Some(value) = input.issued_on.as_deref().filter(|value| !value.is_empty()) {
        if !banto_core::datetime::is_iso_date(value) {
            errors.push(FieldError {
                field: "issuedOn".to_string(),
                message: date_message(),
            });
        }
    }
    if updating && input.version.is_none() {
        errors.push(version_required_error());
    }
    match &input.lines {
        LinesInput::Absent => {}
        LinesInput::Null => errors.push(FieldError {
            field: "lines".to_string(),
            message: LINES_NULL_MESSAGE.to_string(),
        }),
        LinesInput::Rows(rows) if rows.len() > MAX_LINES => errors.push(FieldError {
            field: "lines".to_string(),
            message: format!("明細は{MAX_LINES}行以内で入力してください"),
        }),
        LinesInput::Rows(rows) => {
            for (index, row) in rows.iter().enumerate() {
                check_text(
                    &mut errors,
                    format!("lines.{index}.description"),
                    &row.description,
                    true,
                    MAX_DESCRIPTION_LEN,
                );
                check_integer(
                    &mut errors,
                    format!("lines.{index}.quantity"),
                    row.quantity,
                    MIN_QUANTITY,
                    MAX_QUANTITY,
                );
                check_integer(
                    &mut errors,
                    format!("lines.{index}.unitPrice"),
                    row.unit_price,
                    MIN_UNIT_PRICE,
                    MAX_UNIT_PRICE,
                );
            }
            let mut ids: Vec<i64> = rows.iter().filter_map(|row| row.id).collect();
            let named = ids.len();
            ids.sort_unstable();
            ids.dedup();
            if ids.len() != named || (!updating && named > 0) {
                errors.push(FieldError {
                    field: "lines".to_string(),
                    message: LINE_ID_MESSAGE.to_string(),
                });
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(BantoError::Validation {
            field_errors: errors,
        })
    }
}

/// A validated line's values: `(description, quantity, unit_price)`.
fn line_values(row: &QuoteLineInput) -> (&str, i64, i64) {
    (
        row.description.trim(),
        row.quantity.unwrap_or_default(),
        row.unit_price.unwrap_or_default(),
    )
}

/// The total of validated lines. Cannot overflow: at most [`MAX_LINES`]
/// products of at most `MAX_QUANTITY * MAX_UNIT_PRICE`.
fn total_of(rows: &[QuoteLineInput]) -> i64 {
    rows.iter()
        .map(|row| {
            let (_, quantity, unit_price) = line_values(row);
            quantity * unit_price
        })
        .sum()
}

fn issued_on_of(input: &QuoteInput) -> Option<&str> {
    input.issued_on.as_deref().filter(|value| !value.is_empty())
}

/// Column whitelist for [`QuotesService::list`] (conventions section 6): the
/// only names a sort or a filter may use. The quick search looks in the
/// text columns. Both are folded (#1357: half-width / full-width / kana
/// variants find each other; the grid columns say `searchFold` too). The lines
/// are not listed, so no line column is here.
fn column_map() -> ColumnMap {
    ColumnMap::new()
        .column("id", "id")
        .folded_text_column("title", "title")
        .folded_text_column("customer", "customer")
        .column("issuedOn", "issued_on")
        .column("total", "total")
        .column("updatedAt", "updated_at")
}

const RESOURCE: &str = "quotes";

const HEADER_COLUMNS: &str = "id, title, customer, issued_on, total, updated_at, version";
const SELECT_ROWS: &str =
    "SELECT id, title, customer, issued_on, total, updated_at, version FROM quotes";
const SELECT_COUNT: &str = "SELECT COUNT(*) FROM quotes";
const SELECT_LINES: &str =
    "SELECT id, position, description, quantity, unit_price FROM quote_lines WHERE quote_id = ";
const LINES_ORDER: &str = " ORDER BY position, id";

/// The quote and its lines in ONE statement, so both are of one point in
/// time: on PostgreSQL (READ COMMITTED) two statements see two snapshots,
/// even inside one transaction, and a save between them would pair a parent
/// of one version with the lines of another. The id is bound after this
/// text; [`WITH_LINES_ORDER`] follows.
const SELECT_WITH_LINES: &str = "SELECT q.id, q.title, q.customer, q.issued_on, q.total, \
     q.updated_at, q.version, l.id AS line_id, l.description AS line_description, \
     l.quantity AS line_quantity, l.unit_price AS line_unit_price \
     FROM quotes q LEFT JOIN quote_lines l ON l.quote_id = q.id WHERE q.id = ";
const WITH_LINES_ORDER: &str = " ORDER BY l.position, l.id";

/// `SET version = ...` of every save: +1, but back to 1 at `i64::MAX` instead
/// of overflowing.
const VERSION_BUMP: &str = "CASE WHEN version < 9223372036854775807 THEN version + 1 ELSE 1 END";

/// The fallback text of a conflict (the client shows its own).
const CONFLICT_MESSAGE: &str = "他の人が先にこのレコードを変更しました";

/// Optimistic-lock check: any other value than the stored version - 0, a
/// negative or a future one included - is a `Conflict` carrying the quote
/// with its lines, as read under the lock.
fn check_version(expected: i64, current: &Quote) -> Result<(), BantoError> {
    if expected == current.version {
        return Ok(());
    }
    Err(BantoError::Conflict {
        message: CONFLICT_MESSAGE.to_string(),
        current: serde_json::to_value(current).ok(),
    })
}

/// "Today" as the local date of the machine running the app (`YYYY-MM-DD`),
/// stamped into `updated_at`.
fn local_today() -> String {
    chrono::Local::now()
        .date_naive()
        .format("%Y-%m-%d")
        .to_string()
}

fn missing(id: i64) -> BantoError {
    BantoError::NotFound {
        resource: RESOURCE.to_string(),
        id: id.to_string(),
    }
}

// --- transaction bodies -----------------------------------------------------
//
// Expanded once per backend, like `ItemsService::bulk_delete`: `QueryBuilder`
// is per-backend, and its `push_bind` writes that backend's placeholders
// (conventions section 6). Only constants are pushed as text; every value is
// bound. An early `return Err(..)` drops the transaction, which rolls it
// back: nothing is written unless the commit at the end runs.

/// The stored lines of `$id`, in order. Inside the transaction that locked
/// the parent, so no other save can be between the two reads.
macro_rules! read_lines {
    ($tx:expr, $db:ty, $id:expr) => {{
        let mut select: QueryBuilder<$db> = QueryBuilder::new(SELECT_LINES);
        select.push_bind($id).push(LINES_ORDER);
        select
            .build_query_as::<StoredLine>()
            .fetch_all(&mut *$tx)
            .await
            .map_err(banto_storage::storage_error)?
    }};
}

/// Lock the parent (PostgreSQL `FOR UPDATE`; SQLite holds the writer since
/// `BEGIN IMMEDIATE`), THEN read its lines: `Option<Quote>`. Every writer
/// takes this lock first, so the lines read here belong to the parent row
/// read here.
macro_rules! read_locked {
    ($tx:expr, $db:ty, $lock:expr, $id:expr) => {{
        let mut select: QueryBuilder<$db> = QueryBuilder::new(SELECT_ROWS);
        select.push(" WHERE id = ").push_bind($id).push($lock);
        let header = select
            .build_query_as::<QuoteSummary>()
            .fetch_optional(&mut *$tx)
            .await
            .map_err(banto_storage::storage_error)?;
        match header {
            Some(header) => {
                let lines = read_lines!($tx, $db, $id);
                Some((quote_of(header, &lines), lines))
            }
            None => None,
        }
    }};
}

/// Insert `$rows` (`(position, &QuoteLineInput)`) as lines of `$id`.
macro_rules! insert_lines {
    ($tx:expr, $db:ty, $id:expr, $rows:expr) => {{
        for chunk in $rows.chunks(LINE_CHUNK) {
            let mut insert: QueryBuilder<$db> = QueryBuilder::new(
                "INSERT INTO quote_lines (quote_id, position, description, quantity, unit_price) ",
            );
            insert.push_values(chunk, |mut values, (position, row)| {
                let (description, quantity, unit_price) = line_values(row);
                values
                    .push_bind($id)
                    .push_bind(*position as i64)
                    .push_bind(description)
                    .push_bind(quantity)
                    .push_bind(unit_price);
            });
            insert
                .build()
                .execute(&mut *$tx)
                .await
                .map_err(banto_storage::storage_error)?;
        }
    }};
}

macro_rules! create_in_tx {
    ($pool:expr, $begin:expr, $db:ty, $input:expr, $today:expr) => {{
        let rows: &[QuoteLineInput] = match &$input.lines {
            LinesInput::Rows(rows) => rows,
            _ => &[],
        };
        let mut tx = $pool
            .begin_with($begin)
            .await
            .map_err(banto_storage::storage_error)?;
        let mut insert: QueryBuilder<$db> = QueryBuilder::new(
            "INSERT INTO quotes (title, customer, issued_on, total, updated_at) VALUES (",
        );
        insert
            .separated(", ")
            .push_bind($input.title.trim())
            .push_bind($input.customer.trim())
            .push_bind(issued_on_of(&$input))
            .push_bind(total_of(rows))
            .push_bind($today);
        insert.push(") RETURNING ").push(HEADER_COLUMNS);
        let header = insert
            .build_query_as::<QuoteSummary>()
            .fetch_one(&mut *tx)
            .await
            .map_err(banto_storage::storage_error)?;
        let id = header.id;
        let new: Vec<(usize, &QuoteLineInput)> = rows.iter().enumerate().collect();
        insert_lines!(tx, $db, id, new);
        let lines = read_lines!(tx, $db, id);
        tx.commit().await.map_err(banto_storage::storage_error)?;
        quote_of(header, &lines)
    }};
}

macro_rules! update_in_tx {
    ($pool:expr, $begin:expr, $db:ty, $lock:expr, $id:expr, $input:expr, $version:expr, $today:expr) => {{
        let mut tx = $pool
            .begin_with($begin)
            .await
            .map_err(banto_storage::storage_error)?;
        let Some((previous, stored)) = read_locked!(tx, $db, $lock, $id) else {
            return Err(missing($id));
        };
        check_version($version, &previous)?;
        let total = match &$input.lines {
            LinesInput::Rows(rows) => {
                // Every named id must be a line of THIS quote, as stored now.
                let of_this_quote =
                    |id: i64| stored.iter().find(|line: &&StoredLine| line.id == id);
                if rows
                    .iter()
                    .filter_map(|row| row.id)
                    .any(|id| of_this_quote(id).is_none())
                {
                    return Err(line_id_error());
                }
                // Stored lines the array no longer holds.
                let gone: Vec<i64> = stored
                    .iter()
                    .map(|line| line.id)
                    .filter(|id| !rows.iter().any(|row| row.id == Some(*id)))
                    .collect();
                for chunk in gone.chunks(LINE_CHUNK) {
                    let mut delete: QueryBuilder<$db> =
                        QueryBuilder::new("DELETE FROM quote_lines WHERE quote_id = ");
                    delete.push_bind($id).push(" AND id IN (");
                    {
                        let mut ids = delete.separated(", ");
                        for id in chunk {
                            ids.push_bind(*id);
                        }
                    }
                    delete.push(")");
                    delete
                        .build()
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                }
                // Lines that stay: write the ones whose place or values changed.
                for (position, row) in rows.iter().enumerate() {
                    let Some(line) = row.id.and_then(of_this_quote) else {
                        continue;
                    };
                    let (description, quantity, unit_price) = line_values(row);
                    if line.position == position as i64
                        && line.description == description
                        && line.quantity == quantity
                        && line.unit_price == unit_price
                    {
                        continue;
                    }
                    let mut update: QueryBuilder<$db> =
                        QueryBuilder::new("UPDATE quote_lines SET position = ");
                    update
                        .push_bind(position as i64)
                        .push(", description = ")
                        .push_bind(description)
                        .push(", quantity = ")
                        .push_bind(quantity)
                        .push(", unit_price = ")
                        .push_bind(unit_price)
                        .push(" WHERE id = ")
                        .push_bind(line.id)
                        .push(" AND quote_id = ")
                        .push_bind($id);
                    update
                        .build()
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                }
                let new: Vec<(usize, &QuoteLineInput)> = rows
                    .iter()
                    .enumerate()
                    .filter(|(_, row)| row.id.is_none())
                    .collect();
                insert_lines!(tx, $db, $id, new);
                total_of(rows)
            }
            // No `lines` in the request: the lines and the total stay.
            _ => previous.total,
        };
        let mut update: QueryBuilder<$db> = QueryBuilder::new("UPDATE quotes SET title = ");
        update
            .push_bind($input.title.trim())
            .push(", customer = ")
            .push_bind($input.customer.trim())
            .push(", issued_on = ")
            .push_bind(issued_on_of(&$input))
            .push(", total = ")
            .push_bind(total)
            .push(", updated_at = ")
            .push_bind($today)
            .push(", version = ")
            .push(VERSION_BUMP)
            .push(" WHERE id = ")
            .push_bind($id)
            .push(" RETURNING ")
            .push(HEADER_COLUMNS);
        let header = update
            .build_query_as::<QuoteSummary>()
            .fetch_one(&mut *tx)
            .await
            .map_err(banto_storage::storage_error)?;
        let lines = read_lines!(tx, $db, $id);
        tx.commit().await.map_err(banto_storage::storage_error)?;
        (previous, quote_of(header, &lines))
    }};
}

macro_rules! delete_in_tx {
    ($pool:expr, $begin:expr, $db:ty, $lock:expr, $id:expr, $version:expr) => {{
        let mut tx = $pool
            .begin_with($begin)
            .await
            .map_err(banto_storage::storage_error)?;
        let Some((previous, _)) = read_locked!(tx, $db, $lock, $id) else {
            return Err(missing($id));
        };
        check_version($version, &previous)?;
        // The lines go with the parent (`ON DELETE CASCADE`).
        let mut delete: QueryBuilder<$db> = QueryBuilder::new("DELETE FROM quotes WHERE id = ");
        delete.push_bind($id);
        delete
            .build()
            .execute(&mut *tx)
            .await
            .map_err(banto_storage::storage_error)?;
        tx.commit().await.map_err(banto_storage::storage_error)?;
        previous
    }};
}

/// SQLite: reserve the writer BEFORE reading (a deferred transaction that
/// read first could hit SQLITE_BUSY when it upgrades to a write).
const BEGIN_SQLITE: &str = "BEGIN IMMEDIATE";
/// PostgreSQL: an explicit isolation level - a pool's repeatable-read default
/// would pin the snapshot before the `FOR UPDATE` wait ends.
#[cfg(feature = "postgres")]
const BEGIN_POSTGRES: &str = "BEGIN ISOLATION LEVEL READ COMMITTED";
#[cfg(feature = "postgres")]
const LOCK_POSTGRES: &str = " FOR UPDATE";

/// Service layer of the `quotes` resource. `Clone` is cheap (a `Db` handle
/// and an event sender).
#[derive(Clone)]
pub struct QuotesService {
    db: Db,
    events: Option<broadcast::Sender<ServerEvent>>,
    /// Source of the `updated_at` date; [`local_today`] by default.
    today: fn() -> String,
    /// See [`QuotesService::with_max_rows`]; `None` = no cap.
    max_rows: Option<u64>,
}

impl QuotesService {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            events: None,
            today: local_today,
            max_rows: None,
        }
    }

    /// Replace the "today" source used to stamp `updated_at` (tests pin a
    /// fixed date with this; production keeps the local date).
    pub fn with_today(mut self, today: fn() -> String) -> Self {
        self.today = today;
        self
    }

    /// Cap the number of rows one [`QuotesService::list`] request may return
    /// (off by default; see `ColumnMap::max_rows`).
    pub fn with_max_rows(mut self, max: u64) -> Self {
        self.max_rows = Some(max);
        self
    }

    /// Attach an event sender: every successful write emits
    /// `ServerEvent::ResourceChanged { resource: "quotes" }` after its commit.
    pub fn with_events(mut self, events: broadcast::Sender<ServerEvent>) -> Self {
        self.events = Some(events);
        self
    }

    fn notify_changed(&self) {
        if let Some(tx) = &self.events {
            let _ = tx.send(ServerEvent::ResourceChanged {
                resource: RESOURCE.to_string(),
            });
        }
    }

    /// The quotes WITHOUT their lines (`total` is on the parent).
    pub async fn list(&self, params: ListParams) -> Result<ListResult<QuoteSummary>, BantoError> {
        let mut columns = column_map();
        if let Some(max) = self.max_rows {
            columns = columns.max_rows(max);
        }
        match &self.db {
            Db::Sqlite(pool) => {
                let mut rows_builder: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_ROWS);
                banto_storage::list_query::sqlite::apply_list_params(
                    &mut rows_builder,
                    &columns,
                    &params,
                )?;
                let rows: Vec<QuoteSummary> = rows_builder
                    .build_query_as::<QuoteSummary>()
                    .fetch_all(pool)
                    .await
                    .map_err(banto_storage::storage_error)?;

                let mut count_builder: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_COUNT);
                banto_storage::list_query::sqlite::append_list_where(
                    &mut count_builder,
                    &columns,
                    &params,
                )?;
                let total_count: i64 = count_builder
                    .build_query_scalar()
                    .fetch_one(pool)
                    .await
                    .map_err(banto_storage::storage_error)?;

                Ok(ListResult {
                    rows,
                    total_count: total_count as u64,
                })
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut rows_builder: QueryBuilder<sqlx::Postgres> = QueryBuilder::new(SELECT_ROWS);
                banto_storage::list_query::postgres::apply_list_params(
                    &mut rows_builder,
                    &columns,
                    &params,
                )?;
                let rows: Vec<QuoteSummary> = rows_builder
                    .build_query_as::<QuoteSummary>()
                    .fetch_all(pool)
                    .await
                    .map_err(banto_storage::storage_error)?;

                let mut count_builder: QueryBuilder<sqlx::Postgres> =
                    QueryBuilder::new(SELECT_COUNT);
                banto_storage::list_query::postgres::append_list_where(
                    &mut count_builder,
                    &columns,
                    &params,
                )?;
                let total_count: i64 = count_builder
                    .build_query_scalar()
                    .fetch_one(pool)
                    .await
                    .map_err(banto_storage::storage_error)?;

                Ok(ListResult {
                    rows,
                    total_count: total_count as u64,
                })
            }
        }
    }

    /// The quote with its lines, read by ONE statement ([`SELECT_WITH_LINES`]):
    /// the version, the total and the lines are always of the same save.
    pub async fn get(&self, id: i64) -> Result<Quote, BantoError> {
        let rows = match &self.db {
            Db::Sqlite(pool) => {
                let mut select: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_WITH_LINES);
                select.push_bind(id).push(WITH_LINES_ORDER);
                select.build_query_as::<JoinedRow>().fetch_all(pool).await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut select: QueryBuilder<sqlx::Postgres> = QueryBuilder::new(SELECT_WITH_LINES);
                select.push_bind(id).push(WITH_LINES_ORDER);
                select.build_query_as::<JoinedRow>().fetch_all(pool).await
            }
        }
        .map_err(banto_storage::storage_error)?;
        quote_of_joined(rows).ok_or_else(|| missing(id))
    }

    /// Create a quote with its lines (none when `lines` is absent). The new
    /// quote starts at version 1; a sent `version` is ignored.
    pub async fn create(&self, input: QuoteInput) -> Result<Quote, BantoError> {
        validate_input(&input, false)?;
        let today = (self.today)();
        let quote = match &self.db {
            Db::Sqlite(pool) => create_in_tx!(pool, BEGIN_SQLITE, Sqlite, input, today.as_str()),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                create_in_tx!(pool, BEGIN_POSTGRES, sqlx::Postgres, input, today.as_str())
            }
        };
        self.notify_changed();
        Ok(quote)
    }

    pub async fn update(&self, id: i64, input: QuoteInput) -> Result<Quote, BantoError> {
        self.update_returning_previous(id, input)
            .await
            .map(|(_, quote)| quote)
    }

    /// Save the header and - when `lines` is sent - replace the lines, in one
    /// transaction. Returns `(previous, saved)`, both read in it under the
    /// parent's lock; the audit wiring records their difference.
    ///
    /// Refused before any SQL: an invalid field (`Validation`, every
    /// violation at once), no `version`, `lines: null`, more than
    /// [`MAX_LINES`] lines, the same line id twice. Under the lock: a missing
    /// quote (`NotFound`), another stored version (`Conflict`, `current` =
    /// the quote with its lines), a line id that is not this quote's
    /// (`Validation`). Whatever fails, nothing is written.
    pub async fn update_returning_previous(
        &self,
        id: i64,
        input: QuoteInput,
    ) -> Result<(Quote, Quote), BantoError> {
        validate_input(&input, true)?;
        let Some(version) = input.version else {
            // Unreachable: `validate_input` refused it just above.
            return Err(BantoError::Validation {
                field_errors: vec![version_required_error()],
            });
        };
        let today = (self.today)();
        let pair = match &self.db {
            Db::Sqlite(pool) => update_in_tx!(
                pool,
                BEGIN_SQLITE,
                Sqlite,
                "",
                id,
                input,
                version,
                today.as_str()
            ),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => update_in_tx!(
                pool,
                BEGIN_POSTGRES,
                sqlx::Postgres,
                LOCK_POSTGRES,
                id,
                input,
                version,
                today.as_str()
            ),
        };
        self.notify_changed();
        Ok(pair)
    }

    /// Delete the quote and its lines, and return what was removed (with the
    /// lines, for the audit snapshot). `version` is required: `None` is a
    /// `Validation` on `version`, another stored version a `Conflict` - in
    /// both cases nothing is deleted. A missing id is `NotFound`.
    pub async fn delete_returning_previous(
        &self,
        id: i64,
        version: Option<i64>,
    ) -> Result<Quote, BantoError> {
        let Some(version) = version else {
            return Err(BantoError::Validation {
                field_errors: vec![version_required_error()],
            });
        };
        let previous = match &self.db {
            Db::Sqlite(pool) => delete_in_tx!(pool, BEGIN_SQLITE, Sqlite, "", id, version),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => delete_in_tx!(
                pool,
                BEGIN_POSTGRES,
                sqlx::Postgres,
                LOCK_POSTGRES,
                id,
                version
            ),
        };
        self.notify_changed();
        Ok(previous)
    }
}

#[cfg(test)]
mod tests;
