/**
 * `AttachmentCaller` を各経路が 1 つの関数でだけ作ること（scripts/lib/attachment-caller.mjs、
 * verify-architecture の rule `attachment-guard`、Issue #1140）のテスト。
 * 違反の形を模した入力で落ちることと、テンプレートの実物が通ることを確かめる。
 * 依存を足さない（Node 標準の `node:test` のみ、conventions §3）。
 *
 * 実行: `node --test scripts/attachment-caller.test.mjs`
 */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {
	attachmentCallerLiteralsOutsideBuilder,
	callerLiteralsOutsideBuilder,
	countCallerBuilders,
	directServiceCalls,
	countAttachmentCallerBuilders,
	directAttachmentDeleteCalls,
	directAttachmentUploadCalls,
	withoutTestModules
} from './lib/attachment-caller.mjs';

const stripComments = (src) => src.replace(/\/\/[^\n]*/g, '');

const BUILDER = `
fn attachment_caller<'a>(
    session: &'a AuthenticatedSession,
    permissions: Option<&'a SessionPermissions>,
) -> Result<AttachmentCaller<'a>, BantoError> {
    let role = Role::from_str(&session.identity.role).map_err(|_| BantoError::Forbidden)?;
    Ok(AttachmentCaller {
        username: &session.identity.id,
        role,
        permissions: permissions.unwrap_or(&NO_PERMISSIONS),
    })
}
`;

const GOOD_HANDLER = `
async fn attachments_list(
    State(state): State<AttachmentsReadState>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
) -> Result<Json<Vec<AttachmentMeta>>, ApiError> {
    let caller: AttachmentCaller<'_> = attachment_caller(&session, None)?;
    Ok(Json(list_attachments(&state.attachments, &state.parents, &caller, "items", "1").await?))
}
`;

test('1 つの attachment_caller だけが作る経路は通る', () => {
	const src = BUILDER + GOOD_HANDLER;
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(src, { allowBuilder: true }), []);
	assert.equal(countAttachmentCallerBuilders(src), 1);
});

test('ハンドラがその場で AttachmentCaller を作ると、その関数名で返る', () => {
	const src =
		BUILDER +
		`
async fn attachments_delete(session: AuthenticatedSession) -> Result<StatusCode, ApiError> {
    let caller = AttachmentCaller {
        username: &session.identity.id,
        role: Role::Editor,
        permissions: &SessionPermissions::none(),
    };
    Ok(StatusCode::NO_CONTENT)
}
`;
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(src, { allowBuilder: true }), [
		'attachments_delete'
	]);
});

test('パス付き・改行ありのリテラルも拾い、複数あれば全部返る', () => {
	const src = `
async fn attachments_list_body(state: &AppState) -> Result<(), BantoError> {
    let caller = admin_template_core::attachment_wiring::AttachmentCaller
    {
        username: "a",
        role: Role::Viewer,
        permissions: &held,
    };
    let other = AttachmentCaller { username: "b", role: Role::Viewer, permissions: &held };
    Ok(())
}
`;
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(src, { allowBuilder: true }), [
		'attachments_list_body',
		'attachments_list_body'
	]);
	assert.equal(countAttachmentCallerBuilders(src), 0);
});

test('関数の外（static など）のリテラルは null で返る', () => {
	const src = `
static LOCAL: AttachmentCaller<'static> = AttachmentCaller { username: "local", role: Role::Admin, permissions: &NONE };
${BUILDER}`;
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(src, { allowBuilder: true }), [null]);
});

test('型としての言及と構造体の定義はリテラルではない', () => {
	const src = `
pub struct AttachmentCaller<'a> {
    pub username: &'a str,
    pub role: Role,
    pub permissions: &'a SessionPermissions,
}

pub async fn authorize_attachment_read(
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
) -> Result<bool, BantoError> {
    Ok(true)
}
`;
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(src, { allowBuilder: true }), []);
	assert.equal(countAttachmentCallerBuilders(src), 0);
});

test('attachment_caller が 2 つあれば 2 と数える', () => {
	assert.equal(countAttachmentCallerBuilders(BUILDER + BUILDER), 2);
});

test('withoutTestModules は末尾の試験モジュールを外す', () => {
	const src = `${BUILDER}
#[cfg(test)]
mod tests {
    fn viewer() -> AttachmentCaller<'static> {
        AttachmentCaller { username: "v", role: Role::Viewer, permissions: &NONE }
    }
}
`;
	assert.deepEqual(
		attachmentCallerLiteralsOutsideBuilder(withoutTestModules(src), { allowBuilder: true }),
		[]
	);
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(src, { allowBuilder: true }), ['viewer']);
});

test('許可がなければ attachment_caller の中のリテラルも違反（別の REST モジュールの同名関数）', () => {
	// rest/ の別ファイルに同名のローカル関数を作ってもすり抜けない。
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(BUILDER), ['attachment_caller']);
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(BUILDER, { allowBuilder: false }), [
		'attachment_caller'
	]);
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(BUILDER, { allowBuilder: true }), []);
});

test('経路が AttachmentsService::delete を直接呼ぶと数えられる（改行ありも）', () => {
	const direct = `
async fn attachments_delete(state: State<AttachmentsWriteState>) -> Result<(), ApiError> {
    let meta = state.attachments.delete(id).await?;
    let again = state
        .attachments
        .delete(id)
        .await?;
}
`;
	assert.equal(directAttachmentDeleteCalls(direct), 2);
});

test('delete_attachment 経由・sweep の delete_for_record・読み取りは直接呼びではない', () => {
	const ok = `
async fn attachments_delete(state: State<AttachmentsWriteState>) -> Result<(), ApiError> {
    let detail = delete_attachment(&state.attachments, &state.parents, id).await?;
    let n = state.attachments.delete_for_record("items", "1").await?;
    let bytes = state.attachments.read_body(id).await?;
}
`;
	assert.equal(directAttachmentDeleteCalls(ok), 0);
});

test('経路が AttachmentsService::upload を直接呼ぶと数えられる（改行ありも）', () => {
	const direct = `
async fn attachments_upload(state: State<AttachmentsWriteState>) -> Result<(), ApiError> {
    let meta = state.attachments.upload(input).await?;
    let again = state
        .attachments
        .upload(NewAttachment { resource })
        .await?;
}
`;
	assert.equal(directAttachmentUploadCalls(direct), 2);
});

test('upload_attachment 経由・uploadable_attachment_parent は直接呼びではない', () => {
	const ok = `
async fn attachments_upload(state: State<AttachmentsWriteState>) -> Result<(), ApiError> {
    if !uploadable_attachment_parent(&state.parents, &caller, &resource, &id).await? {}
    let meta = upload_attachment(&state.attachments, &state.parents, input).await?;
    let meta = admin_template_core::attachment_wiring::upload_attachment(
        &state.attachments,
        &parents,
        input,
    )
    .await?;
}
`;
	assert.equal(directAttachmentUploadCalls(ok), 0);
});

const WIRING = 'apps/admin-template/core/src/attachment_wiring.rs';
const hasAttachments = fs.existsSync(new URL(`../${WIRING}`, import.meta.url));

// 添付を外したアプリ（scaffold）には実物が無いので飛ばす。
test(
	'テンプレートの実物: 配線層は作らず、両経路は attachment_caller 1 つだけが作る',
	{
		skip: !hasAttachments
	},
	() => {
		const read = (rel) =>
			withoutTestModules(
				stripComments(fs.readFileSync(new URL(`../${rel}`, import.meta.url), 'utf8'))
			);
		const wiring = read(WIRING);
		assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(wiring), []);
		assert.equal(countAttachmentCallerBuilders(wiring), 0);
		for (const rel of [
			'apps/admin-template/core/src/rest/attachments.rs',
			'apps/admin-template/src-tauri/src/lib.rs'
		]) {
			const src = read(rel);
			assert.deepEqual(
				attachmentCallerLiteralsOutsideBuilder(src, { allowBuilder: true }),
				[],
				rel
			);
			assert.equal(countAttachmentCallerBuilders(src), 1, rel);
			assert.equal(directAttachmentDeleteCalls(src), 0, rel);
			assert.equal(directAttachmentUploadCalls(src), 0, rel);
		}
	}
);

// 一般の形（レコードのコメントの rule `comment-guard` が使う。Issue #1365）。
test('callerLiteralsOutsideBuilder: 別の構造体と作る関数の名前でも同じ決まりで見る', () => {
	const src = `
pub struct CommentCaller<'a> { pub uid: Option<&'a str> }
fn comment_caller<'a>(actor: &'a AuditActor) -> CommentCaller<'a> {
    CommentCaller { uid: actor.uid.as_deref() }
}
async fn comments_update(req: Req) {
    let caller = CommentCaller { uid: req.uid.as_deref() };
}
`;
	assert.deepEqual(
		callerLiteralsOutsideBuilder(src, 'CommentCaller', 'comment_caller', { allowBuilder: true }),
		['comments_update']
	);
	// 作る関数を許さない（配線層）なら、その関数も数える。定義 `struct …<'a> {` は当たらない。
	assert.deepEqual(callerLiteralsOutsideBuilder(src, 'CommentCaller', 'comment_caller'), [
		'comment_caller',
		'comments_update'
	]);
	assert.equal(countCallerBuilders(src, 'CommentCaller', 'comment_caller'), 1);
	// 添付の名前では当たらない（構造体ごとに別々に見る）。
	assert.deepEqual(attachmentCallerLiteralsOutsideBuilder(src), []);
});

test('directServiceCalls: 挙げたメソッドだけを、改行を挟んでも拾う', () => {
	const src = `
let row = state.comments.get(id).await?;
state
    .comments
    .delete(id, version)
    .await?;
comments.delete_for_record("items", "1").await?;
create_comment(&state.comments, &parents, &caller, resource, id, body).await?;
other.update(1);
`;
	assert.deepEqual(
		directServiceCalls(src, 'comments', ['list_for_record', 'get', 'create', 'update', 'delete']),
		['get', 'delete']
	);
});
