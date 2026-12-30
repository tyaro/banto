/**
 * `pnpm banto add resource` の `"bulkEdit": [...]`（Issue #1362）で足す Rust の部分: サービスの
 * 一括更新（`bulk_update`）、REST の `POST /api/<name>/bulk-update`、Tauri の
 * `<name>_bulk_update` と、それぞれの試験。手本は items（`core/src/items.rs` の `bulk_update`、
 * docs/design/bulk-edit-design.md §4・§5）。
 *
 * 指定が無いときは何も足さない（どの関数も空文字を返す）ので、出力はこの指定が無いころと
 * 1 バイトも変わらない。
 *
 * 行・リソースの名前を局所変数に使わない（`row`・`entry`・`changes` など固定の名前だけ）。
 * 単数形がどんな名前でも、ここの変数と重ならないようにするため（add-resource-names.mjs の
 * BULK_*）。
 *
 * add-resource-rust.mjs とは互いに import し合う（見本の値の関数を借りる）。どちらも関数の中で
 * しか相手を呼ばないので、読み込みの順は問題にならない。
 */
import { sampleJson, sampleNumber, sampleText } from './add-resource-rust.mjs';

/** `null` で空にできる欄か（任意の text・textarea・number・date。checkbox は必ず値を持つ）。 */
const nullable = (field) => !field.required && field.type !== 'checkbox';

/** 一括編集で変える欄を、フィールド定義の順で返す（Rust の型と SQL はこの順）。 */
function bulkFields(spec) {
	const names = new Set(spec.bulkEdit.map((field) => field.name));
	return spec.fields.filter((field) => names.has(field.name));
}

/** `<行の型>BulkChanges` の欄の型。空にできる欄は `Option<Option<T>>`。 */
function changesType(field) {
	const inner = field.type === 'number' ? 'i64' : field.type === 'checkbox' ? 'bool' : 'String';
	return nullable(field) ? `Option<Option<${inner}>>` : `Option<${inner}>`;
}

/** 行に `changes` を当てた後の、入力の型の欄の値（`self` は changes、`row` は今の行）。 */
function appliedExpr(field, isBulk) {
	const col = field.column;
	if (!isBulk) {
		if (field.type === 'number' || field.type === 'checkbox') return `row.${col}`;
		if (field.type === 'date' && field.required) return `Some(row.${col}.clone())`;
		return `row.${col}.clone()`;
	}
	switch (field.type) {
		case 'number':
		case 'checkbox':
			return `self.${col}.unwrap_or(row.${col})`;
		case 'date':
			return field.required
				? `Some(self.${col}.clone().unwrap_or_else(|| row.${col}.clone()))`
				: `match &self.${col} {
                Some(value) => value.clone(),
                None => row.${col}.clone(),
            }`;
		default:
			return field.required
				? `self.${col}.clone().unwrap_or_else(|| row.${col}.clone())`
				: `match &self.${col} {
                Some(value) => value.clone().unwrap_or_default(),
                None => row.${col}.clone(),
            }`;
	}
}

/** この欄を書くと行が変わるか（保存される形にそろえてから、今の値と比べる）。 */
function differsExpr(field) {
	const col = field.column;
	switch (field.type) {
		case 'number':
		case 'checkbox':
			return `self.${col}.is_some_and(|value| value != row.${col})`;
		case 'date':
			return field.required
				? `self.${col}.as_deref().is_some_and(|value| value != row.${col}.as_str())`
				: `self.${col}.as_ref().is_some_and(|value| {
                value.as_deref().filter(|date| !date.is_empty()) != row.${col}.as_deref()
            })`;
		default:
			return field.required
				? `self.${col}.as_deref().is_some_and(|value| value.trim() != row.${col}.as_str())`
				: `self.${col}.as_ref().is_some_and(|value| {
                value.as_deref().unwrap_or_default().trim() != row.${col}.as_str()
            })`;
	}
}

/** UPDATE の SET に、送られた欄だけを足す（1 件の更新と同じ形で保存する）。 */
function setClause(field) {
	const col = field.column;
	let binding;
	let pattern = `Some(value) = &changes.${col}`;
	switch (field.type) {
		case 'number':
		case 'checkbox':
			pattern = `Some(value) = changes.${col}`;
			binding = 'value';
			break;
		case 'date':
			binding = field.required ? 'value.clone()' : 'value.clone().filter(|date| !date.is_empty())';
			break;
		default:
			binding = field.required
				? 'value.trim().to_string()'
				: 'value.as_deref().unwrap_or_default().trim().to_string()';
	}
	return `            if let ${pattern} {
                update.push("${col} = ").push_bind(${binding}).push(", ");
            }`;
}

/**
 * 試験で使う「見本と違う、検証を通る値」。`json` は要求に書く値、`row` は行の型での値、
 * `changes` は読み取った `<行の型>BulkChanges` の欄の中身（外側の `Some` を除く）。
 */
function changedValue(field) {
	switch (field.type) {
		case 'number': {
			const sample = sampleNumber(field);
			// 必須で min と max が同じ欄は、名前の検査が先に断っている。
			const value =
				sample + 1 <= field.max ? sample + 1 : sample - 1 >= field.min ? sample - 1 : null;
			if (value === null) return { json: 'null', row: 'None', changes: 'None' };
			return field.required
				? { json: `${value}`, row: `${value}`, changes: `${value}` }
				: { json: `${value}`, row: `Some(${value})`, changes: `Some(${value})` };
		}
		case 'checkbox':
			return { json: 'true', row: 'true', changes: 'true' };
		case 'date': {
			const text = '"2031-03-04".to_string()';
			return field.required
				? { json: '"2031-03-04"', row: text, changes: text }
				: { json: '"2031-03-04"', row: `Some(${text})`, changes: `Some(${text})` };
		}
		default: {
			const text = `"${sampleText(field, 'Changed')}".to_string()`;
			return {
				json: `"${sampleText(field, 'Changed')}"`,
				row: text,
				changes: nullable(field) ? `Some(${text})` : text
			};
		}
	}
}

/** 見本の値を読み取った `<行の型>BulkChanges` の欄の中身（外側の `Some` を除く）。 */
function sampleChanges(field) {
	const inner =
		field.type === 'number'
			? `${sampleNumber(field)}`
			: field.type === 'checkbox'
				? 'false'
				: field.type === 'date'
					? '"2031-02-03".to_string()'
					: `"${sampleText(field)}".to_string()`;
	return nullable(field) ? `Some(${inner})` : inner;
}

/** 空にした後の、行の型での値。 */
const emptiedRow = (field) => (field.isText ? 'String::new()' : 'None');

/** 検証で落ちる値（`json!` の中の式）。作れなければ null。 */
function invalidJson(field) {
	if (field.type === 'number') return `${field.max + 1}`;
	if (field.type === 'date') return '"2031-02-30"';
	if (field.isText && field.required) return '"   "';
	if (field.isText && field.max !== undefined) return `"x".repeat(${field.max + 1})`;
	return null;
}

/** 行を直に書き換えて、検証に落ちる値にする SQL の値（SQLite）。作れなければ null。 */
function brokenSql(field) {
	if (field.type === 'number') return `${field.max + 1}`;
	if (field.type === 'date') return "'2031-02-30'";
	if (field.isText && field.required) return "''";
	return null;
}

/** 全部の一括編集の欄を、見本と違う値にする `changes`（`json!` の中身）。 */
function changedJson(spec) {
	return `{ ${bulkFields(spec)
		.map((field) => `"${field.name}": ${changedValue(field).json}`)
		.join(', ')} }`;
}

/** `bulkEdit` に無い欄（あれば最初の 1 つ）。「指定外の欄は断る」試験に使う。 */
const outsideField = (spec) => {
	const names = new Set(spec.bulkEdit.map((field) => field.name));
	return spec.fields.find((field) => !names.has(field.name)) ?? null;
};

/**
 * 通る `changes` に、指定外の欄を 1 つ足したもの（無ければ、固定の列 `id`）。通る欄と一緒に送るのは、
 * 指定外の欄を黙って捨てる実装だと要求が通ってしまい、試験が落ちるようにするため（捨てた残りが空なら、
 * 別の理由で 400 になって見分けられない）。
 */
function outsideJson(spec) {
	const outside = outsideField(spec);
	const extra = outside ? `"${outside.name}": ${sampleJson(outside)}` : '"id": 2';
	return `${changedJson(spec).slice(0, -2)}, ${extra} }`;
}

/** `bulkEdit` が無いときの、サービスへの差し込み（すべて空）。 */
const NO_BULK_SERVICE = { types: '', helpers: '', method: '', tests: '' };

/** サービス（`core/src/<name>.rs`）へ足す部分。 */
export function bulkService(spec) {
	if (!spec.bulkEdit) return NO_BULK_SERVICE;
	const { name, singular, rowType, inputType, serviceType, fields } = spec;
	const changes = `${rowType}BulkChanges`;
	const bulk = bulkFields(spec);
	const bulkNames = new Set(bulk.map((field) => field.name));
	const listed = bulk.map((field) => `\`${field.name}\``).join(', ');
	const nullables = bulk.filter(nullable);
	const nullNote =
		nullables.length === 0
			? `/// Every field here is a required column, so \`null\` is refused (see
/// [\`present\`]).`
			: nullables.length === bulk.length
				? `/// Every field here may be emptied: \`null\` empties it, an absent field is
/// left alone (see [\`present\`]).`
				: `/// \`null\` empties a field that may be empty (${nullables
						.map((field) => `\`${field.name}\``)
						.join(', ')}) and is refused
/// for the others; an absent field is left alone (see [\`present\`]).`;

	const types = `
/// Upper bound on rows named by a single [\`${serviceType}::bulk_update\`] call
/// (docs/design/bulk-edit-design.md B3): one transaction, and one audit row
/// a changed row.
pub const MAX_BULK_UPDATE_ROWS: usize = 1_000;

/// How many ids one \`IN (...)\` list of a bulk update carries (well under
/// the bind limit of either backend).
const BULK_UPDATE_CHUNK: usize = 500;

/// One row of a bulk update. The \`version\` is **required**: the bulk update
/// has no last-write-wins overwrite.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BulkUpdateItem {
    pub id: i64,
    pub version: i64,
}

/// A field of [\`${changes}\`] that is in the request. For a field that must
/// have a value (\`Option<T>\`), \`null\` is not a value of \`T\`: it is an error
/// rather than "leave it alone" (which a plain \`Option<T>\` with \`default\`
/// would make of it). For a field that may be emptied (\`Option<Option<T>>\`)
/// absent = \`None\` (leave it) and \`null\` = \`Some(None)\` (empty it).
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// The fields a bulk update may set (\`"bulkEdit"\` of the field definition
/// this file was generated from: ${listed}), each to ONE
/// value for every row. Only a field that is in the request changes; any
/// other field - one that is not listed, \`id\`, a typo - is refused
/// (\`deny_unknown_fields\`), so what a screen sends cannot widen it. To let
/// the bulk edit set another field, add it here, to the methods below and to
/// \`bulkEdit\` of the frontend definition
/// (\`src/lib/banto/resources/${spec.camel}.ts\`) - never a field whose value
/// must be unique.
${nullNote}
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ${changes} {
${bulk
	.map(
		(field) =>
			`    #[serde(default, deserialize_with = "present")]\n    pub ${field.column}: ${changesType(field)},`
	)
	.join('\n')}
}

impl ${changes} {
    fn is_empty(&self) -> bool {
        ${bulk.map((field) => `self.${field.column}.is_none()`).join('\n            && ')}
    }

    /// Whether the request sets \`field\` (a name [\`validate_input\`] uses).
    fn sets(&self, field: &str) -> bool {
        match field {
${bulk.map((field) => `            "${field.name}" => self.${field.column}.is_some(),`).join('\n')}
            _ => false,
        }
    }

    /// \`row\` as it would be after the change, as the input of a single
    /// update: what [\`validate_input\`] checks.
    fn applied_to(&self, row: &${rowType}) -> ${inputType} {
        ${inputType} {
${fields
	.map((field) => `            ${field.column}: ${appliedExpr(field, bulkNames.has(field.name))},`)
	.join('\n')}
            version: None,
        }
    }

    /// Whether writing the request would change \`row\`: a field it sets
    /// differs from the stored value (compared as it would be stored).
    fn differs_from(&self, row: &${rowType}) -> bool {
        ${bulk.map(differsExpr).join('\n            || ')}
    }
}

/// Body of a bulk update, the same on REST
/// (\`POST /api/${name}/bulk-update\`) and Tauri (\`${name}_bulk_update\`):
/// \`{ "kind": "ids", "items": [{ "id", "version" }], "changes": { .. } }\`.
/// There is no "everything the filters match" kind: the client sends the
/// ids and versions it showed the user.
///
/// Both wirings hand the raw JSON to [\`BulkUpdateRequest::from_value\`], so a
/// body of the wrong shape is the same \`BadRequest\` on both.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum BulkUpdateRequest {
    Ids {
        items: Vec<BulkUpdateItem>,
        changes: ${changes},
    },
}

impl BulkUpdateRequest {
    /// Read a request body. Anything that is not the shape above - an
    /// unknown field anywhere, a missing \`version\`, a \`null\` for a field
    /// that must have a value, another \`kind\` - is a \`BadRequest\` (400),
    /// not the transport's own rejection.
    pub fn from_value(body: serde_json::Value) -> Result<Self, BantoError> {
        serde_json::from_value(body)
            .map_err(|err| BantoError::BadRequest(format!("一括更新の要求を読めません: {err}")))
    }
}

/// Wire result of a bulk update (\`{ updated, unchanged }\`), the same on REST
/// and Tauri: the rows that were written, and the rows that already had the
/// values and were left alone.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BulkUpdateResult {
    pub updated: usize,
    pub unchanged: usize,
}

impl From<&BulkUpdated> for BulkUpdateResult {
    fn from(updated: &BulkUpdated) -> Self {
        Self {
            updated: updated.changed.len(),
            unchanged: updated.unchanged,
        }
    }
}

/// What [\`${serviceType}::bulk_update\`] did: each written row as
/// \`(before, after)\` in the order of the ids, and how many rows it left
/// alone because they already had the values.
#[derive(Debug, Clone, PartialEq)]
pub struct BulkUpdated {
    pub changed: Vec<(${rowType}, ${rowType})>,
    pub unchanged: usize,
}

/// The audit rows of one bulk update, as \`routes::record_writes\` /
/// \`record_writes_as\` take them: for each row that was **written** its id
/// and the \`detail\` of a single update ([\`${singular}_update_detail\`], so
/// only the fields marked \`audit: true\` are recorded) plus
/// \`bulk: { id, count }\`. \`bulk.id\` is one random id shared by the rows of
/// this request, \`bulk.count\` the number of rows the request wrote. A row
/// that was left alone gets no audit row. Both wirings call this, so REST
/// and Tauri record the same shape (conventions section 1).
///
/// One request can add up to [\`MAX_BULK_UPDATE_ROWS\`] audit rows: mind the
/// retention of the audit log when the bulk edit is used a lot.
pub fn ${singular}_bulk_update_audit_rows(
    updated: &BulkUpdated,
) -> Vec<(String, Option<serde_json::Value>)> {
    let bulk = serde_json::json!({
        "id": uuid::Uuid::new_v4().to_string(),
        "count": updated.changed.len(),
    });
    updated
        .changed
        .iter()
        .map(|(before, after)| {
            let mut detail = ${singular}_update_detail(before, after);
            detail["bulk"] = bulk.clone();
            (after.id.to_string(), Some(detail))
        })
        .collect()
}
`;

	const helpers = `
/// The conflict of a bulk update that names a row which is gone${
		spec.trash ? ' (deleted for\n/// good or in the trash)' : ''
	}: a \`Conflict\` without \`current\`. The selection the
/// user confirmed no longer exists, which is what a stale version says too.
const BULK_UPDATE_MISSING_MESSAGE: &str = "更新対象の一部が既に削除されています";

/// Every field violation of one row in a single line.
fn format_field_errors(field_errors: &[banto_core::FieldError]) -> String {
    field_errors
        .iter()
        .map(|error| format!("{}: {}", error.field, error.message))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Read - and, on PostgreSQL, lock (\`$lock\` = \`" FOR UPDATE"\`) - the rows of
/// \`$ids\` inside \`$tx\`, expanded once per backend. \`$ids\` must be in
/// ascending order: the chunks follow it and \`ORDER BY id\` makes each
/// statement take its locks in the same order. Every bulk operation on
/// \`${name}\` must lock in this one order, so two of them naming the same
/// rows wait for each other in a line instead of each holding a row the
/// other wants (a deadlock on PostgreSQL, which ends one of the two with an
/// error). An id with no row is simply not in the answer, which is sorted by
/// id.
macro_rules! lock_rows_by_id {
    ($tx:expr, $db:ty, $lock:expr, $ids:expr) => {{
        let ids: &[i64] = $ids;
        let mut rows: Vec<${rowType}> = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(BULK_UPDATE_CHUNK) {
            let mut select: QueryBuilder<$db> = QueryBuilder::new(SELECT_ROWS);
            select.push(" WHERE id IN (");
            {
                let mut list = select.separated(", ");
                for id in chunk {
                    list.push_bind(*id);
                }
            }
            select.push(") ORDER BY id").push($lock);
            rows.extend(
                select
                    .build_query_as::<${rowType}>()
                    .fetch_all(&mut *$tx)
                    .await
                    .map_err(banto_storage::storage_error)?,
            );
        }
        rows
    }};
}

/// Transaction body of [\`${serviceType}::bulk_update\`], expanded once per
/// backend (the \`QueryBuilder\` type is per backend). \`$items\` is the
/// request's rows sorted by id. Every early \`return Err(..)\` / \`?\` drops the
/// transaction, which rolls it back: no row is written unless the commit at
/// the end runs.
macro_rules! bulk_update_in_tx {
    ($pool:expr, $begin:expr, $db:ty, $lock:expr, $items:expr, $changes:expr, $today:expr) => {{
        let items: &[&BulkUpdateItem] = $items;
        let changes: &${changes} = $changes;
        let mut tx = $pool
            .begin_with($begin)
            .await
            .map_err(banto_storage::storage_error)?;
        let order: Vec<i64> = items.iter().map(|entry| entry.id).collect();
        let locked = lock_rows_by_id!(tx, $db, $lock, &order);
        // 1. Every row is there and at the version the client read.
        let mut rows = locked.iter();
        let mut current: Vec<&${rowType}> = Vec::with_capacity(items.len());
        for entry in items {
            // Both are sorted by id, so the rows line up unless one is gone.
            match rows.next() {
                Some(row) if row.id == entry.id => {
                    check_version(Some(entry.version), row)?;
                    current.push(row);
                }
                _ => {
                    return Err(BantoError::Conflict {
                        message: BULK_UPDATE_MISSING_MESSAGE.to_string(),
                        current: None,
                    })
                }
            }
        }
        // 2. Every row passes the rules of a single update as it would be
        //    after the change - also a row that is left alone.
        let mut to_write: Vec<i64> = Vec::new();
        for row in &current {
            match validate_input(&changes.applied_to(row)) {
                Err(BantoError::Validation { field_errors }) => {
                    return Err(bulk_update_validation_error(
                        row.id,
                        changes,
                        field_errors,
                    ))
                }
                other => other?,
            }
            if changes.differs_from(row) {
                to_write.push(row.id);
            }
        }
        // 3. Write the rows that change - and only the fields of \`changes\`,
        //    stored as a single update stores them.
        let mut written: std::collections::HashMap<i64, ${rowType}> =
            std::collections::HashMap::with_capacity(to_write.len());
        for chunk in to_write.chunks(BULK_UPDATE_CHUNK) {
            let mut update: QueryBuilder<$db> = QueryBuilder::new("UPDATE ${name} SET ");
${bulk.map(setClause).join('\n')}
            update
                .push("updated_at = ")
                .push_bind($today.clone())
                .push(", version = ")
                .push(VERSION_BUMP)
                .push(" WHERE id IN (");
            {
                let mut list = update.separated(", ");
                for id in chunk {
                    list.push_bind(*id);
                }
            }
            update.push(") ").push(RETURNING);
            let after: Vec<${rowType}> = update
                .build_query_as::<${rowType}>()
                .fetch_all(&mut *tx)
                .await
                .map_err(banto_storage::storage_error)?;
            written.extend(after.into_iter().map(|row| (row.id, row)));
        }
        let mut changed: Vec<(${rowType}, ${rowType})> = Vec::with_capacity(to_write.len());
        for row in &current {
            if to_write.binary_search(&row.id).is_err() {
                continue;
            }
            let Some(after) = written.remove(&row.id) else {
                // Unreachable while the rows are locked; never commit an
                // update that is not the one that was checked.
                return Err(BantoError::Storage(format!(
                    "bulk update: row {} was not written",
                    row.id
                )));
            };
            changed.push(((*row).clone(), after));
        }
        if !written.is_empty() {
            return Err(BantoError::Storage(format!(
                "bulk update wrote {} rows it did not check",
                written.len()
            )));
        }
        let unchanged = current.len() - changed.len();
        if !changed.is_empty() {
            tx.commit().await.map_err(banto_storage::storage_error)?;
        }
        BulkUpdated { changed, unchanged }
    }};
}

/// The \`Validation\` error of a bulk update whose row \`id\` would break a
/// rule. A violation on a field the request sets is the request's own (the
/// same for every row) and goes back as that field's error, like a single
/// update's. A row that breaks a rule on a field the request does not touch
/// (it was like that before) cannot be fixed in the request: the error is on
/// \`items\` and names the row.
fn bulk_update_validation_error(
    id: i64,
    changes: &${changes},
    errors: Vec<banto_core::FieldError>,
) -> BantoError {
    let (own, other): (Vec<banto_core::FieldError>, Vec<banto_core::FieldError>) = errors
        .into_iter()
        .partition(|error| changes.sets(&error.field));
    let field_errors = if own.is_empty() {
        vec![banto_core::FieldError {
            field: "items".to_string(),
            message: format!("行 {id}: {}", format_field_errors(&other)),
        }]
    } else {
        own
    };
    BantoError::Validation { field_errors }
}
`;

	const method = `
    /// Set the fields of \`changes\` on every row of \`items\`
    /// (docs/design/bulk-edit-design.md section 4), all or nothing in ONE
    /// transaction. The rows are locked in the order of their ids, whatever
    /// order the request names them in; each must exist at the \`version\` the request
    /// names and pass the rules of a single update as it would be after the
    /// change ([\`validate_input\`]). A row that already has the values is not
    /// written: its version, \`updated_at\` and audit trail do not move.
    ///
    /// - \`BadRequest\` before any SQL: no field in \`changes\`, no rows, more
    ///   than [\`MAX_BULK_UPDATE_ROWS\`], or the same id twice.
    /// - \`Conflict\`: a stale version (\`current\`: that row, as a single
    ///   update answers) or a row that is gone (no \`current\`).
    /// - \`Validation\`: see [\`bulk_update_validation_error\`].
    ///
    /// On those three nothing changes. **Any other error (\`Storage\`) is an
    /// unknown outcome**: usually the transaction was rolled back, but when
    /// only the answer to the COMMIT was lost every row is changed - and then
    /// there is no event and no audit row either. A caller must not say
    /// "nothing was changed" or send the request again by itself; it reads
    /// the rows again.
    ///
    /// Emits one \`resource_changed\` event for the whole request, and none
    /// when no row was written. The service stays audit-unaware: the wiring
    /// turns the answer into audit rows with
    /// [\`${singular}_bulk_update_audit_rows\`].
    pub async fn bulk_update(
        &self,
        request: &BulkUpdateRequest,
    ) -> Result<BulkUpdated, BantoError> {
        let BulkUpdateRequest::Ids { items, changes } = request;
        if changes.is_empty() {
            return Err(BantoError::BadRequest(
                "変更する項目がありません".to_string(),
            ));
        }
        let mut seen = std::collections::HashSet::with_capacity(items.len());
        if let Some(duplicate) = items.iter().find(|entry| !seen.insert(entry.id)) {
            return Err(BantoError::BadRequest(format!(
                "同じ id が2回指定されています: {}",
                duplicate.id
            )));
        }
        if items.is_empty() {
            return Err(BantoError::BadRequest("更新対象がありません".to_string()));
        }
        if items.len() > MAX_BULK_UPDATE_ROWS {
            return Err(BantoError::BadRequest(format!(
                "一度に更新できるのは{MAX_BULK_UPDATE_ROWS}件までです"
            )));
        }
        // Ascending ids: the order the rows are locked in.
        let mut sorted: Vec<&BulkUpdateItem> = items.iter().collect();
        sorted.sort_unstable_by_key(|entry| entry.id);
        let today = (self.today)();

        let updated = match &self.db {
            Db::Sqlite(pool) => bulk_update_in_tx!(
                pool,
                "BEGIN IMMEDIATE",
                Sqlite,
                "",
                &sorted,
                changes,
                today
            ),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => bulk_update_in_tx!(
                pool,
                "BEGIN ISOLATION LEVEL READ COMMITTED",
                sqlx::Postgres,
                " FOR UPDATE",
                &sorted,
                changes,
                today
            ),
        };
        if !updated.changed.is_empty() {
            self.notify_changed();
        }
        Ok(updated)
    }
`;

	return { types, helpers, method, tests: bulkServiceTests(spec) };
}

/** 生成するサービスの試験に足す、一括更新の分。 */
function bulkServiceTests(spec) {
	const { name, singular, rowType, serviceType } = spec;
	const changes = `${rowType}BulkChanges`;
	const bulk = bulkFields(spec);
	const nullables = bulk.filter(nullable);
	const outside = outsideField(spec);
	const allChanged = changedJson(spec);
	const expectedFields = bulk
		.map((field) => `                ${field.column}: ${changedValue(field).row},`)
		.join('\n');

	// 検証に落ちる値を作れる、最初の一括編集の欄。
	const invalid = bulk.find((field) => invalidJson(field) !== null) ?? null;
	// 行を直に壊せる、最初の指定外の欄。
	const names = new Set(bulk.map((field) => field.name));
	const broken =
		spec.fields.find((field) => !names.has(field.name) && brokenSql(field) !== null) ?? null;
	const ruleTest =
		invalid || broken
			? `
    /// The rules are a single update's. A violation on a field of \`changes\`
    /// is that field's error; a row that breaks a rule on another field is
    /// named in an error on \`items\`. Either way no row changes.
    #[tokio::test]
    async fn bulk_update_checks_each_row_with_the_rules_of_a_single_update() {
        let service = service().await;
        let a = service.create(sample_input()).await.expect("create");
        let b = service.create(sample_input()).await.expect("create");
        let both = [(a.id, 1), (b.id, 1)];
        let field_errors = |result: Result<BulkUpdated, BantoError>| match result {
            Err(BantoError::Validation { field_errors }) => field_errors,
            other => panic!("expected a validation error, got {other:?}"),
        };
${
	invalid
		? `
        let before = all_rows(&service).await;
        let errors = field_errors(
            service
                .bulk_update(&bulk_request(
                    &both,
                    serde_json::json!({ "${invalid.name}": ${invalidJson(invalid)} }),
                ))
                .await,
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].field, "${invalid.name}");
        assert_eq!(all_rows(&service).await, before);
`
		: ''
}${
					broken
						? `
        // The second row breaks a rule on a field the request does not set.
        sqlx::query("UPDATE ${name} SET ${broken.column} = ${brokenSql(broken)} WHERE id = ?")
            .bind(b.id)
            .execute(service.db.as_sqlite().expect("sqlite"))
            .await
            .expect("break the row");
        let before = all_rows(&service).await;
        let errors = field_errors(
            service
                .bulk_update(&bulk_request(&both, serde_json::json!(${allChanged})))
                .await,
        );
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].field, "items");
        assert!(
            errors[0]
                .message
                .starts_with(&format!("行 {}: ${broken.name}: ", b.id)),
            "{errors:?}"
        );
        assert_eq!(all_rows(&service).await, before, "the first row stays too");
`
						: ''
				}    }
`
			: '';

	const nullTest =
		nullables.length > 0
			? `
    /// \`null\` empties a field that may be empty; a field that is not in the
    /// request stays as it was.
    #[tokio::test]
    async fn bulk_update_empties_a_field_on_null_and_leaves_an_absent_one_alone() {
        let service = service().await;
        let row = service.create(sample_input()).await.expect("create");
${nullables
	.map(
		(field) => `
        let updated = service
            .bulk_update(&bulk_request(
                &[(row.id, row.version)],
                serde_json::json!({ "${field.name}": null }),
            ))
            .await
            .expect("empty ${field.name}");
        let expected = ${rowType} {
            ${field.column}: ${emptiedRow(field)},
            version: row.version + 1,
            ..row.clone()
        };
        assert_eq!(updated.changed, vec![(row, expected.clone())]);
        assert_eq!(service.get(expected.id).await.expect("get"), expected);
        let row = expected;
`
	)
	.join('')}
        // Already empty: \`null\` again writes nothing.
        let updated = service
            .bulk_update(&bulk_request(
                &[(row.id, row.version)],
                serde_json::json!({ "${nullables[nullables.length - 1].name}": null }),
            ))
            .await
            .expect("empty it again");
        assert_eq!((updated.changed.len(), updated.unchanged), (0, 1));
        assert_eq!(service.get(row.id).await.expect("get"), row);
    }
`
			: '';

	// 欄ごとの、null と欠落の読み分け。
	const wireChecks = bulk
		.map((field) => {
			const value = `
        let BulkUpdateRequest::Ids { changes, .. } =
            read(serde_json::json!({ "${field.name}": ${sampleJson(field)} })).expect("${field.name}: a value");
        assert_eq!(changes.${field.column}, Some(${sampleChanges(field)}));`;
			return nullable(field)
				? `${value}
        let BulkUpdateRequest::Ids { changes, .. } =
            read(serde_json::json!({ "${field.name}": null })).expect("${field.name}: null empties it");
        assert_eq!(changes.${field.column}, Some(None));`
				: `${value}
        let result = read(serde_json::json!({ "${field.name}": null }));
        assert!(
            matches!(result, Err(BantoError::BadRequest(_))),
            "${field.name}: null is not a value: {result:?}"
        );`;
		})
		.join('');

	return `
    // --- The bulk update ("bulkEdit") ---

    fn bulk_request(items: &[(i64, i64)], changes: serde_json::Value) -> BulkUpdateRequest {
        let items: Vec<serde_json::Value> = items
            .iter()
            .map(|&(id, version)| serde_json::json!({ "id": id, "version": version }))
            .collect();
        BulkUpdateRequest::from_value(
            serde_json::json!({ "kind": "ids", "items": items, "changes": changes }),
        )
        .expect("a well-formed request")
    }

    async fn all_rows(service: &${serviceType}) -> Vec<${rowType}> {
        let mut rows = service
            .list(ListParams::default())
            .await
            .expect("list")
            .rows;
        rows.sort_by_key(|row| row.id);
        rows
    }

    #[tokio::test]
    async fn bulk_update_sets_only_the_sent_fields_with_one_event() {
        let (events, mut rx) = broadcast::channel(16);
        let service = service().await.with_events(events);
        let a = service.create(sample_input()).await.expect("create");
        let b = service.create(sample_input()).await.expect("create");
        let keep = service.create(sample_input()).await.expect("create");
        while rx.try_recv().is_ok() {}
        let changes = serde_json::json!(${allChanged});

        // The rows are named in the other order than their ids.
        let updated = service
            .bulk_update(&bulk_request(&[(b.id, 1), (a.id, 1)], changes.clone()))
            .await
            .expect("bulk update");
        assert_eq!(updated.unchanged, 0);
        let ids: Vec<i64> = updated.changed.iter().map(|(_, after)| after.id).collect();
        assert_eq!(ids, vec![a.id, b.id], "in the order of the ids");
        for (before, after) in &updated.changed {
            // Nothing but the fields of \`changes\` and the version moves.
            let expected = ${rowType} {
${expectedFields}
                version: before.version + 1,
                ..before.clone()
            };
            assert_eq!(after, &expected);
            assert_eq!(&service.get(after.id).await.expect("get"), after);
        }
        assert_eq!(service.get(keep.id).await.expect("get"), keep);
        assert!(rx.try_recv().is_ok(), "one event for the whole request");
        assert!(rx.try_recv().is_err(), "not one event a row");

        // A row that already has the values is not written: its version
        // stays, and it is counted as \`unchanged\`.
        let updated = service
            .bulk_update(&bulk_request(&[(a.id, 2), (keep.id, 1)], changes.clone()))
            .await
            .expect("bulk update");
        assert_eq!(
            serde_json::to_value(BulkUpdateResult::from(&updated)).expect("json"),
            serde_json::json!({ "updated": 1, "unchanged": 1 })
        );
        assert_eq!(updated.changed[0].1.id, keep.id);
        assert_eq!(service.get(a.id).await.expect("get").version, 2);
        assert!(rx.try_recv().is_ok(), "one event");

        // Every row already has the values: nothing is written, no event.
        let before = all_rows(&service).await;
        let updated = service
            .bulk_update(&bulk_request(
                &[(a.id, 2), (b.id, 2), (keep.id, 2)],
                changes,
            ))
            .await
            .expect("bulk update");
        assert_eq!((updated.changed.len(), updated.unchanged), (0, 3));
        assert_eq!(all_rows(&service).await, before);
        assert!(rx.try_recv().is_err(), "nothing written, no event");
        assert!(${singular}_bulk_update_audit_rows(&updated).is_empty());
    }

    #[tokio::test]
    async fn bulk_update_is_all_or_nothing() {
        let (events, mut rx) = broadcast::channel(16);
        let service = service().await${spec.trash ? '.with_trash()' : ''}.with_events(events);
        let a = service.create(sample_input()).await.expect("create");
        let b = service.create(sample_input()).await.expect("create");
        let mut input = sample_input();
        input.version = Some(b.version);
        let b = service.update(b.id, input).await.expect("update");
        assert_eq!(b.version, 2);
${
	spec.trash
		? `        let trashed = service.create(sample_input()).await.expect("create");
        service
            .delete_as(trashed.id, None, Some("alice"))
            .await
            .expect("delete");
`
		: ''
}        while rx.try_recv().is_ok() {}
        let before = all_rows(&service).await;
        let changes = serde_json::json!(${allChanged});

        // One stale version - on the LAST row - refuses the first one too.
        match service
            .bulk_update(&bulk_request(&[(a.id, 1), (b.id, 1)], changes.clone()))
            .await
        {
            Err(BantoError::Conflict {
                current: Some(current),
                ..
            }) => {
                assert_eq!(current["id"], b.id);
                assert_eq!(current["version"], 2);
            }
            other => panic!("expected a conflict with the current row, got {other:?}"),
        }
        assert_eq!(all_rows(&service).await, before);

        // A row that is gone${spec.trash ? ', or in the trash,' : ''} is a conflict (no \`current\`).
        for gone in [i64::MAX${spec.trash ? ', trashed.id' : ''}] {
            let missing = service
                .bulk_update(&bulk_request(&[(a.id, 1), (gone, 1)], changes.clone()))
                .await;
            assert!(
                matches!(missing, Err(BantoError::Conflict { current: None, .. })),
                "{missing:?}"
            );
            assert_eq!(all_rows(&service).await, before);
        }
        assert!(rx.try_recv().is_err(), "a refusal must not emit an event");

        let updated = service
            .bulk_update(&bulk_request(&[(a.id, 1), (b.id, 2)], changes))
            .await
            .expect("bulk update");
        assert_eq!((updated.changed.len(), updated.unchanged), (2, 0));
    }
${ruleTest}${nullTest}
    /// 1 to [\`MAX_BULK_UPDATE_ROWS\`] distinct rows and at least one field.
    #[tokio::test]
    async fn bulk_update_takes_exactly_the_limit_and_refuses_the_rest() {
        let service = service().await;
        let changes = serde_json::json!(${allChanged});
        let over: Vec<(i64, i64)> = (1..=MAX_BULK_UPDATE_ROWS as i64 + 1)
            .map(|id| (id, 1))
            .collect();
        for request in [
            bulk_request(&[(1, 1)], serde_json::json!({})),
            bulk_request(&[], changes.clone()),
            bulk_request(&[(1, 1), (2, 1), (1, 1)], changes.clone()),
            bulk_request(&over, changes.clone()),
        ] {
            let result = service.bulk_update(&request).await;
            assert!(
                matches!(result, Err(BantoError::BadRequest(_))),
                "{result:?}"
            );
        }

        // Exactly the limit goes through, in more than one chunk.
        let mut rows = Vec::with_capacity(MAX_BULK_UPDATE_ROWS);
        for _ in 0..MAX_BULK_UPDATE_ROWS {
            let row = service.create(sample_input()).await.expect("create");
            rows.push((row.id, row.version));
        }
        let updated = service
            .bulk_update(&bulk_request(&rows, changes))
            .await
            .expect("the limit");
        assert_eq!(
            (updated.changed.len(), updated.unchanged),
            (MAX_BULK_UPDATE_ROWS, 0)
        );
        assert!(all_rows(&service).await.iter().all(|row| row.version == 2));
    }

    /// An absent field is left alone and \`null\` is told from it, field by
    /// field; a field that is not in \`bulkEdit\`, a fixed column, a missing
    /// version and another \`kind\` are refused (400), wherever they are.
    #[test]
    fn bulk_update_request_wire_shape() {
        let read = |changes: serde_json::Value| {
            BulkUpdateRequest::from_value(serde_json::json!({
                "kind": "ids",
                "items": [{ "id": 1, "version": 3 }],
                "changes": changes,
            }))
        };
        // Absent: every field is left alone.
        let BulkUpdateRequest::Ids { items, changes } =
            read(serde_json::json!({})).expect("no field is well-formed");
        assert_eq!(items, vec![BulkUpdateItem { id: 1, version: 3 }]);
        assert_eq!(changes, ${changes}::default());
${wireChecks}

        let item = serde_json::json!([{ "id": 1, "version": 3 }]);
        let ok = serde_json::json!(${allChanged});
        for bad in [
            // A field the bulk update may not set, fixed columns, a typo.
${outside ? `            serde_json::json!({ "kind": "ids", "items": item, "changes": ${outsideJson(spec)} }),\n` : ''}            serde_json::json!({ "kind": "ids", "items": item, "changes": { "id": 2 } }),
            serde_json::json!({ "kind": "ids", "items": item, "changes": { "version": 2 } }),
            serde_json::json!({ "kind": "ids", "items": item, "changes": { "updatedAt": "2031-02-03" } }),
            serde_json::json!({ "kind": "ids", "items": item, "changes": { "__typo": 1 } }),
            // The version is required.
            serde_json::json!({ "kind": "ids", "items": [{ "id": 1 }], "changes": ok }),
            serde_json::json!({ "kind": "ids", "items": [{ "id": 1, "version": null }], "changes": ok }),
            serde_json::json!({ "kind": "ids", "items": [{ "id": 1, "version": 3, "x": 1 }], "changes": ok }),
            // The envelope.
            serde_json::json!({ "kind": "ids", "items": item, "changes": ok, "filters": [] }),
            serde_json::json!({ "kind": "ids", "items": item }),
            serde_json::json!({ "kind": "ids", "changes": ok }),
            serde_json::json!({ "kind": "filter", "items": item, "changes": ok }),
            serde_json::json!({ "items": item, "changes": ok }),
            serde_json::json!([]),
        ] {
            let result = BulkUpdateRequest::from_value(bad.clone());
            assert!(
                matches!(result, Err(BantoError::BadRequest(_))),
                "{bad}: {result:?}"
            );
        }
    }

    /// One audit row a written row: a single update's detail plus the same
    /// \`bulk.id\` and the number of written rows.
    #[tokio::test]
    async fn bulk_update_audit_rows_are_a_single_updates_detail_plus_the_bulk_mark() {
        let service = service().await;
        let a = service.create(sample_input()).await.expect("create");
        let b = service.create(sample_input()).await.expect("create");
        let updated = service
            .bulk_update(&bulk_request(
                &[(a.id, 1), (b.id, 1)],
                serde_json::json!(${allChanged}),
            ))
            .await
            .expect("bulk update");

        let rows = ${singular}_bulk_update_audit_rows(&updated);
        let ids: Vec<&str> = rows.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, vec![a.id.to_string(), b.id.to_string()]);
        let bulk = rows[0].1.as_ref().expect("detail")["bulk"].clone();
        assert_eq!(bulk["count"], 2);
        assert_eq!(bulk["id"].as_str().map(str::len), Some(36));
        for ((_, detail), (before, after)) in rows.iter().zip(&updated.changed) {
            let mut single = ${singular}_update_detail(before, after);
            single["bulk"] = bulk.clone();
            assert_eq!(detail.as_ref(), Some(&single));
        }
        // Another request gets another id.
        let other = ${singular}_bulk_update_audit_rows(&updated);
        assert_ne!(other[0].1.as_ref().expect("detail")["bulk"]["id"], bulk["id"]);
    }
`;
}

/** REST（`core/src/rest/<name>.rs`）の口。指定が無ければ空。 */
export function bulkRestHandler(spec) {
	if (!spec.bulkEdit) return '';
	const { name, singular } = spec;
	return `
/// \`POST /api/${name}/bulk-update\` (docs/design/bulk-edit-design.md sections
/// 4-5): set the same values on many rows in one all-or-nothing transaction,
/// \`editor\`+ (the same \`WriteState\`/\`RoleGuard\` as the other write routes).${
		spec.machineTokens
			? `
/// The route is not in [\`MACHINE_ROUTES\`]: a machine token may not bulk-update.`
			: ''
	}
/// The body is a [\`crate::${name}::BulkUpdateRequest\`]
/// (\`{ kind: "ids", items: [{ id, version }], changes }\`), read by
/// [\`crate::${name}::BulkUpdateRequest::from_value\`] so a body of the wrong
/// shape is the usual \`ErrorBody\` (\`400 bad_request\`) - the same answer the
/// Tauri \`${name}_bulk_update\` command gives. The answer is
/// \`{ updated, unchanged }\`.
///
/// A stale version or a missing id is a \`409\` \`conflict\`, a rule broken a
/// \`422\`; either way nothing changes and nothing is audited. A \`5xx\` (or no
/// answer) does not tell whether the rows changed: the client reads them
/// again and never resends by itself. A success writes one
/// \`action: "update"\` entry for each row that was WRITTEN
/// ([\`crate::${name}::${singular}_bulk_update_audit_rows\`]: a single update's
/// detail plus \`bulk: { id, count }\`) in one \`record_writes\`, and none for
/// a row that already had the values.
async fn ${name}_bulk_update(
    State(state): State<WriteState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<crate::${name}::BulkUpdateResult>, ApiError> {
    let request = crate::${name}::BulkUpdateRequest::from_value(body)?;
    let updated = state.${name}.bulk_update(&request).await?;
    let rows = crate::${name}::${singular}_bulk_update_audit_rows(&updated);
    if !rows.is_empty() {
        banto_server::routes::record_writes(&state.audit, &actor, "update", "${name}", rows).await;
    }
    Ok(Json(crate::${name}::BulkUpdateResult::from(&updated)))
}
`;
}

/** REST の試験。指定が無ければ空。 */
export function bulkRestTests(spec) {
	if (!spec.bulkEdit) return '';
	const { name, serviceType } = spec;
	const bulk = bulkFields(spec);
	const allChanged = changedJson(spec);
	const invalid = bulk.find((field) => invalidJson(field) !== null) ?? null;
	const machine = spec.machineTokens
		? `

    /// A machine token writes like its role on the routes of
    /// \`MACHINE_ROUTES\` - and the bulk update is not one of them.
    #[tokio::test]
    async fn a_machine_token_cannot_bulk_update() {
        use crate::settings::SettingsService;

        let db = crate::db::init_db_memory().await.expect("init_db_memory");
        let settings = SettingsService::new(db.clone());
        let audit = AuditLogService::new(db.clone());
        let auth = AuthState::new(
            |_, _| Box::pin(async { None }),
            SessionValidation::DisabledNoRevocation,
        );
        let router = ${name}_router(
            ${serviceType}::new(db.clone()),
            MachineTokens::new(&settings, true),
            audit.clone(),
            auth,
        );
        let input = serde_json::from_value(json!({ "name": "writer", "role": "editor" }))
            .expect("token input");
        let issued = settings.issue_machine_token(input).await.expect("issue");
        let writer = &issued.token;

        let created = create(&router, writer).await;
        let id = created["id"].as_i64().expect("id");
        let response = bulk_update(
            &router,
            Some(writer),
            bulk_update_body(&[(id, 1)], json!(${allChanged})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        // The row is as it was (a single read is on the token's routes).
        let response = router
            .clone()
            .oneshot(request(
                "GET",
                &format!("/api/${name}/{id}"),
                Some(writer),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(body_json(response).await, created);
        let actions: Vec<String> = audit_entries(&audit)
            .await
            .into_iter()
            .map(|entry| entry.0)
            .collect();
        assert_eq!(actions, ["create"]);
    }`
		: '';
	return `

    // --- The bulk update ("bulkEdit") ---

    fn bulk_update_body(items: &[(i64, i64)], changes: Value) -> Value {
        let items: Vec<Value> = items
            .iter()
            .map(|&(id, version)| json!({ "id": id, "version": version }))
            .collect();
        json!({ "kind": "ids", "items": items, "changes": changes })
    }

    async fn bulk_update(
        router: &Router,
        token: Option<&str>,
        body: Value,
    ) -> axum::response::Response {
        router
            .clone()
            .oneshot(request(
                "POST",
                "/api/${name}/bulk-update",
                token,
                Some(body),
            ))
            .await
            .unwrap()
    }

    async fn read_row(router: &Router, token: &str, id: i64) -> Value {
        let response = router
            .clone()
            .oneshot(request(
                "GET",
                &format!("/api/${name}/{id}"),
                Some(token),
                None,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        body_json(response).await
    }

    /// One \`update\` entry for each row that was WRITTEN, with the detail of
    /// a single update plus the shared \`bulk\` mark; none for a row that
    /// already had the values.
    #[tokio::test]
    async fn a_bulk_update_is_recorded_as_one_update_entry_a_written_row() {
        let (router, audit, _admin, editor, _viewer) = router_with_role_tokens().await;
        let a = create(&router, &editor).await["id"].as_i64().expect("id");
        let b = create(&router, &editor).await["id"].as_i64().expect("id");
        let changes = json!(${allChanged});

        let response = bulk_update(
            &router,
            Some(&editor),
            bulk_update_body(&[(b, 1), (a, 1)], changes.clone()),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            body_json(response).await,
            json!({ "updated": 2, "unchanged": 0 })
        );
        for id in [a, b] {
            let row = read_row(&router, &editor, id).await;
            assert_eq!(row["version"], 2);
            for (field, value) in changes.as_object().expect("an object") {
                assert_eq!(&row[field], value, "{field}");
            }
        }

        // The same values again: nothing is written, nothing is recorded.
        let response = bulk_update(
            &router,
            Some(&editor),
            bulk_update_body(&[(a, 2), (b, 2)], changes),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            body_json(response).await,
            json!({ "updated": 0, "unchanged": 2 })
        );
        assert_eq!(read_row(&router, &editor, a).await["version"], 2);

        let entries = audit_entries(&audit).await;
        let expected: Vec<(String, String, String, String)> =
            ["create", "create", "update", "update"]
                .into_iter()
                .map(|action| {
                    (
                        action.to_string(),
                        "ok".to_string(),
                        "editor".to_string(),
                        "rest".to_string(),
                    )
                })
                .collect();
        assert_eq!(entries, expected);

        let mut rows = audit
            .list(ListParams::default())
            .await
            .expect("audit list")
            .rows;
        rows.sort_by_key(|row| row.id);
        let updates: Vec<_> = rows.iter().filter(|row| row.action == "update").collect();
        let details: Vec<Value> = updates
            .iter()
            .map(|row| serde_json::from_str(row.detail.as_deref().expect("detail")).expect("json"))
            .collect();
        let entity_ids: Vec<Option<String>> =
            updates.iter().map(|row| row.entity_id.clone()).collect();
        assert_eq!(entity_ids, [Some(a.to_string()), Some(b.to_string())]);
        assert_eq!(details[0]["bulk"]["count"], 2);
        assert_eq!(details[0]["bulk"]["id"].as_str().map(str::len), Some(36));
        assert_eq!(details[0]["bulk"], details[1]["bulk"]);
        assert!(details.iter().all(|detail| detail["changes"].is_array()));
    }

    /// A stale version or a missing row (409), a field the bulk update may
    /// not set or a missing version (400)${invalid ? ' and a broken rule (422)' : ''} change nothing
    /// and record nothing.
    #[tokio::test]
    async fn a_refused_bulk_update_changes_nothing_and_is_not_audited() {
        let (router, audit, _admin, editor, _viewer) = router_with_role_tokens().await;
        let a = create(&router, &editor).await;
        let b = create(&router, &editor).await;
        let (a_id, b_id) = (
            a["id"].as_i64().expect("id"),
            b["id"].as_i64().expect("id"),
        );
        let changes = json!(${allChanged});

        // The stale version is on the LAST row: the first one stays too.
        for (items, kind) in [
            (vec![(a_id, 1), (b_id, 7)], "conflict"),
            (vec![(a_id, 1), (i64::MAX, 1)], "conflict"),
        ] {
            let response = bulk_update(
                &router,
                Some(&editor),
                bulk_update_body(&items, changes.clone()),
            )
            .await;
            assert_eq!(response.status(), StatusCode::CONFLICT, "{items:?}");
            assert_eq!(body_json(response).await["kind"], kind);
        }
        for body in [
            bulk_update_body(&[(a_id, 1), (b_id, 1)], json!(${outsideJson(spec)})),
            bulk_update_body(&[(a_id, 1), (b_id, 1)], json!({})),
            json!({ "kind": "ids", "items": [{ "id": a_id }], "changes": changes }),
            json!({}),
        ] {
            let response = bulk_update(&router, Some(&editor), body.clone()).await;
            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(body_json(response).await["kind"], "bad_request");
        }
${
	invalid
		? `        let response = bulk_update(
            &router,
            Some(&editor),
            bulk_update_body(
                &[(a_id, 1), (b_id, 1)],
                json!({ "${invalid.name}": ${invalidJson(invalid)} }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body_json(response).await["kind"], "validation");
`
		: ''
}
        assert_eq!(read_row(&router, &editor, a_id).await, a);
        assert_eq!(read_row(&router, &editor, b_id).await, b);
        let actions: Vec<String> = audit_entries(&audit)
            .await
            .into_iter()
            .map(|entry| entry.0)
            .collect();
        assert_eq!(actions, ["create", "create"]);
    }

    #[tokio::test]
    async fn a_viewer_cannot_bulk_update_and_the_refusal_is_recorded_as_denied() {
        let (router, audit, _admin, editor, viewer) = router_with_role_tokens().await;
        let created = create(&router, &editor).await;
        let id = created["id"].as_i64().expect("id");

        let response = bulk_update(
            &router,
            Some(&viewer),
            bulk_update_body(&[(id, 1)], json!(${allChanged})),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(body_json(response).await["kind"], "forbidden");
        assert_eq!(read_row(&router, &viewer, id).await, created);

        let entries = audit_entries(&audit).await;
        let last = entries.last().expect("an entry");
        assert_eq!(
            (last.0.as_str(), last.1.as_str(), last.2.as_str(), last.3.as_str()),
            ("denied", "denied", "viewer", "rest")
        );
        assert_eq!(entries.len(), 2, "{entries:?}");
    }${machine}`;
}

/** rest/mod.rs の Route table に足す行。 */
export function bulkRouteTableRow(spec) {
	const { name } = spec;
	const fields = bulkFields(spec)
		.map((field) => `${field.name}?`)
		.join(', ');
	return `//! | POST   | \`/api/${name}/bulk-update\` | \`{ kind: "ids", items: [{ id, version }], changes: { ${fields} } }\` | \`{ updated, unchanged }\` (editor+, no machine token; all or nothing; a body of another shape, no field, no row, more than 1,000 rows or an id twice -> 400, a stale version or a missing row -> 409, a rule broken -> 422; one \`update\` audit row a row written) |`;
}

/** Tauri のコマンド。指定が無ければ空。 */
export function bulkTauriCommands(spec) {
	if (!spec.bulkEdit) return '';
	const { name, singular } = spec;
	const core = `admin_template_core::${name}`;
	return `
/// The Tauri twin of REST's \`POST /api/${name}/bulk-update\` (conventions
/// section 1): the same \`editor\` floor, the same request read by the same
/// \`BulkUpdateRequest::from_value\` (\`request\` is the JSON REST takes as its
/// body, so a wrong shape is the same \`BadRequest\`), the same all-or-nothing
/// update, and the same audit rows: one \`action: "update"\` entry for each
/// row that was written, in one \`record_writes_as\`. A refusal changes
/// nothing and records nothing.
async fn ${name}_bulk_update_body(
    state: &AppState,
    request: serde_json::Value,
) -> Result<${core}::BulkUpdateResult, BantoError> {
    let actor = require_role(state, Role::Editor, "${name}").await?;
    let request = ${core}::BulkUpdateRequest::from_value(request)?;
    let updated = state.resources.${name}.bulk_update(&request).await?;
    let rows = ${core}::${singular}_bulk_update_audit_rows(&updated);
    if !rows.is_empty() {
        banto_server::routes::record_writes_as(
            &state.audit,
            Some(&actor.actor),
            "tauri",
            "update",
            "${name}",
            rows,
        )
        .await;
    }
    Ok(${core}::BulkUpdateResult::from(&updated))
}

#[tauri::command]
async fn ${name}_bulk_update(
    state: State<'_, AppState>,
    request: serde_json::Value,
) -> Result<${core}::BulkUpdateResult, BantoError> {
    ${name}_bulk_update_body(&state, request).await
}
`;
}

/** 「パスワードの変更が先」の試験に足す 1 件。指定が無ければ空。 */
export function bulkTauriPendingCheck(spec) {
	if (!spec.bulkEdit) return '';
	const { name } = spec;
	return `
    let result = ${name}_bulk_update_body(
        &state,
        ${name}_bulk_update_request(&[(1, 1)], serde_json::json!(${changedJson(spec)})),
    )
    .await;
    assert!(matches!(result, Err(BantoError::Forbidden)), "{result:?}");`;
}

/** Tauri の試験。指定が無ければ空。 */
export function bulkTauriTests(spec) {
	if (!spec.bulkEdit) return '';
	const { name } = spec;
	const allChanged = changedJson(spec);
	return `
fn ${name}_bulk_update_request(
    items: &[(i64, i64)],
    changes: serde_json::Value,
) -> serde_json::Value {
    let items: Vec<serde_json::Value> = items
        .iter()
        .map(|&(id, version)| serde_json::json!({ "id": id, "version": version }))
        .collect();
    serde_json::json!({ "kind": "ids", "items": items, "changes": changes })
}

#[tokio::test]
async fn ${name}_viewer_bulk_update_is_forbidden_and_recorded_as_denied() {
    let state = ${name}_state_as(Role::Viewer).await;
    let seeded = state
        .resources
        .${name}
        .create(${name}_sample_input())
        .await
        .expect("seed");

    let result = ${name}_bulk_update_body(
        &state,
        ${name}_bulk_update_request(&[(seeded.id, 1)], serde_json::json!(${allChanged})),
    )
    .await;
    assert!(matches!(result, Err(BantoError::Forbidden)), "{result:?}");
    assert_eq!(
        state.resources.${name}.get(seeded.id).await.expect("get"),
        seeded
    );
    assert_eq!(
        ${name}_audit_entries(&state).await,
        vec![(
            "denied".to_string(),
            "denied".to_string(),
            "tauri".to_string()
        )]
    );
}

/// One \`update\` entry for each row that was WRITTEN, with the same detail
/// as REST's (a single update's plus the shared \`bulk\` mark), and none for
/// a row that already had the values.
#[tokio::test]
async fn ${name}_bulk_update_records_one_update_entry_a_written_row() {
    let state = ${name}_state_as(Role::Editor).await;
    let a = ${name}_create_body(&state, ${name}_sample_input())
        .await
        .expect("create");
    let b = ${name}_create_body(&state, ${name}_sample_input())
        .await
        .expect("create");
    let changes = serde_json::json!(${allChanged});

    let result = ${name}_bulk_update_body(
        &state,
        ${name}_bulk_update_request(&[(b.id, 1), (a.id, 1)], changes.clone()),
    )
    .await
    .expect("bulk update");
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        serde_json::json!({ "updated": 2, "unchanged": 0 })
    );
    for id in [a.id, b.id] {
        let row = state.resources.${name}.get(id).await.expect("get");
        assert_eq!(row.version, 2);
        let row = serde_json::to_value(&row).unwrap();
        for (field, value) in changes.as_object().expect("an object") {
            assert_eq!(&row[field], value, "{field}");
        }
    }

    // The same values again: nothing is written, nothing is recorded.
    let result = ${name}_bulk_update_body(
        &state,
        ${name}_bulk_update_request(&[(a.id, 2), (b.id, 2)], changes),
    )
    .await
    .expect("bulk update");
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        serde_json::json!({ "updated": 0, "unchanged": 2 })
    );

    let expected: Vec<(String, String, String)> = ["create", "create", "update", "update"]
        .into_iter()
        .map(|action| (action.to_string(), "ok".to_string(), "tauri".to_string()))
        .collect();
    assert_eq!(${name}_audit_entries(&state).await, expected);

    let mut rows = state
        .audit
        .list(banto_core::ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.sort_by_key(|row| row.id);
    let updates: Vec<_> = rows
        .iter()
        .filter(|row| row.resource == "${name}" && row.action == "update")
        .collect();
    let details: Vec<serde_json::Value> = updates
        .iter()
        .map(|row| serde_json::from_str(row.detail.as_deref().expect("detail")).expect("json"))
        .collect();
    let entity_ids: Vec<Option<String>> = updates.iter().map(|row| row.entity_id.clone()).collect();
    assert_eq!(entity_ids, [Some(a.id.to_string()), Some(b.id.to_string())]);
    assert_eq!(details[0]["bulk"]["count"], 2);
    assert_eq!(details[0]["bulk"]["id"].as_str().map(str::len), Some(36));
    assert_eq!(details[0]["bulk"], details[1]["bulk"]);
}

/// A stale version or a missing row (\`Conflict\`) and a request of the wrong
/// shape (\`BadRequest\`, the same as REST's 400) change nothing and record
/// nothing.
#[tokio::test]
async fn a_refused_${name}_bulk_update_changes_nothing_and_is_not_audited() {
    let state = ${name}_state_as(Role::Editor).await;
    let a = ${name}_create_body(&state, ${name}_sample_input())
        .await
        .expect("create");
    let b = ${name}_create_body(&state, ${name}_sample_input())
        .await
        .expect("create");
    let changes = serde_json::json!(${allChanged});
    let both = [(a.id, 1), (b.id, 1)];

    for request in [
        ${name}_bulk_update_request(&[(a.id, 1), (b.id, 7)], changes.clone()),
        ${name}_bulk_update_request(&[(a.id, 1), (i64::MAX, 1)], changes.clone()),
    ] {
        let result = ${name}_bulk_update_body(&state, request).await;
        assert!(
            matches!(result, Err(BantoError::Conflict { .. })),
            "{result:?}"
        );
    }
    for request in [
        ${name}_bulk_update_request(&both, serde_json::json!(${outsideJson(spec)})),
        ${name}_bulk_update_request(&both, serde_json::json!({})),
        ${name}_bulk_update_request(&[], changes.clone()),
        ${name}_bulk_update_request(&[(a.id, 1), (a.id, 1)], changes.clone()),
        serde_json::json!({ "kind": "ids", "items": [{ "id": a.id }], "changes": changes }),
        serde_json::json!({}),
    ] {
        let result = ${name}_bulk_update_body(&state, request.clone()).await;
        assert!(
            matches!(result, Err(BantoError::BadRequest(_))),
            "{request}: {result:?}"
        );
    }

    assert_eq!(state.resources.${name}.get(a.id).await.expect("get"), a);
    assert_eq!(state.resources.${name}.get(b.id).await.expect("get"), b);
    let actions: Vec<String> = ${name}_audit_entries(&state)
        .await
        .into_iter()
        .map(|entry| entry.0)
        .collect();
    assert_eq!(actions, vec!["create".to_string(), "create".to_string()]);
}
`;
}
