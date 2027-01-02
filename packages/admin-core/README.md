# @banto/admin-core

Banto の refine ライクなヘッドレスコア。リソース登録、`DataProvider`/
`AuthProvider` の抽象、Runes ベースのコンポーザブル（`createListResource`/
`createFormResource` 等）を提供する。バックエンドは Tauri `invoke()` を
既定に、InMemory/HTTP 実装へ差し替え可能（spec §3）。

## 使用例

```ts
import { initBanto, createInMemoryDataProvider, createListResource } from '@banto/admin-core';
import type { AuthProvider } from '@banto/admin-core';

const authProvider: AuthProvider = {
	login: async () => ({ success: true }),
	logout: async () => {},
	check: async () => true,
	getIdentity: async () => ({ id: '1', name: 'demo' })
};

initBanto({
	dataProvider: createInMemoryDataProvider({ items: { rows: [{ id: 1, name: 'ペン' }] } }),
	authProvider,
	resources: [{ name: 'items', label: '商品' }]
});

const items = createListResource('items');
await items.load();
console.log(items.rows, items.totalCount);
```

読み込みの失敗は `items.error` に入り、トーストにも出る。画面の中で `error` を見せるなら、
`createListResource('items', { notify: false })` でトーストを止める。

## ブロック読み込みの一覧の失敗（`WindowedListResource`・`SnapshotListResource`）

`createWindowedListResource(resource, options)` と
`createSnapshotListResource(fetcher, options)`（spec §4.1、
[ADR-0015](../../docs/adr/0015-snapshot-list-resource.md)）は、失敗を同じ形で
出す。`failures` はブロック順・ブロックごとに 1 件の `ListBlockErrorFailure`
（`{ block, kind: 'error', code, error }`。`SnapshotListResource` はこれに
`{ block, kind: 'expired' }` が加わる）。種類は `code`（`ListBlockFailureCode`:
`'request'`・`'timeout'`・`'malformed'`、`SnapshotListResource` だけ
`'boundaryMismatch'` も）で見分け、文言は比べない。データソース（`getList` や
取得関数）が投げた `ProviderError` は同じオブジェクトのまま `error` に入る
（`code: 'request'`）。それ以外の値と、リソースが自分で作る失敗は
`ListBlockError`（`isListBlockError()` で判定）。リソースが自分で作る失敗の
文言は `messages` で差し替え（既定は英語）、失敗ごとのトーストは `notify` で
止められる。

```ts
import { createWindowedListResource } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';

const items = createWindowedListResource('items', {
	messages: {
		timeout: (ms) => m['items.loadTimeout']({ seconds: Math.round(ms / 1000) }),
		malformed: () => m['items.malformedResult']()
	}
});

// `refresh()` の間も表示中の行は保たれ、`failures` は取り直しが済んだブロックから更新される。
const loadFailed = $derived(items.failures.length > 0);
```

`SnapshotListResource` は `messages` に `boundaryMismatch` も渡せる。

```ts
import { createSnapshotListResource } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';

const list = createSnapshotListResource(fetchBlock, {
	messages: {
		timeout: (ms) => m['list.timeout']({ seconds: Math.round(ms / 1000) }),
		boundaryMismatch: () => m['list.boundaryMismatch'](),
		malformed: () => m['list.malformed']()
	},
	// 画面に出すのでトーストは出さない（述語で失敗ごとに決めてもよい）。
	notify: false
});

// 種類ごとに最も前のブロックの失敗を出す。
const timedOut = $derived(list.failures.find((f) => f.kind === 'error' && f.code === 'timeout'));
```

`expired` は今の世代が失効して続きを読まないことを示す（`failures` の
`kind: 'expired'` は、そのブロックの取得が成功するまで前の世代の分も残る）。

## 古い非同期結果を捨てる（`createRequestOwner`）

画像の読み込み・ファイルの読込・保存の応答待ちのあいだに対象や画面が変わったとき、古い結果を
反映せず、途中で作った一時資源（object URL・ImageBitmap など）を一度だけ解放するための部品
（shared-primitives-upstream-plan §3.1）。画面・controller ごとに 1 つ作り、unmount で `dispose()` する。

```ts
import { createRequestOwner } from '@banto/admin-core';

const requests = createRequestOwner();
let busy = $derived(requests.busy('image'));

async function loadImage(file: File) {
	const request = requests.begin('image'); // 同じ key の前の要求は失効し、signal が abort される
	try {
		// abort できない処理は最後まで走る。得た資源は hold して寿命を要求に預ける
		const bitmap = request.hold(await createImageBitmap(file), (b) => b.close());
		// 失効していたら adopt は false（model もエラーも上書きしない。bitmap は finish で閉じる）
		if (request.adopt(bitmap)) model.image = bitmap; // 採用した資源は model へ移る（閉じられない）
	} catch (error) {
		if (request.isCurrent()) model.error = error;
	} finally {
		request.finish(); // 未採用の資源を解放。旧要求の finish は新要求の busy を解かない
	}
}

// 対象が変わったら（どの変化で失効させるかはアプリが決める）
function onCropChanged() {
	requests.invalidate('image');
}
// unmount で
onDestroy(() => requests.dispose());
```

- `signal` は取り消せる処理（`fetch` など）に渡す。取り消せない処理は `isCurrent()` で結果を捨てる。
- 完了済みの副作用（OS の clipboard への書き込みなど）は巻き戻さない。失効で約束するのは、
  古い結果をもとに次の操作（切り取り元の削除など）をしないことまで。
- 認証の credential revision（`sessionController`）の代わりにはしない。

## UI 設定の provider（`UiSettingsProvider`）と `updateUiSetting`

画面の記憶（テーマ・配置など）を、文字列のキーと値で読み書きする口（Issue #786）。実装は 3 つ:
`createLocalUiSettings`（localStorage）・`createTauriUiSettings`（Tauri のコマンド）・`createHttpUiSettings`（REST）。

```ts
interface UiSettingsProvider {
	get(key: string): Promise<{ value: string | null; revision: string }>;
	set(
		key: string,
		value: string,
		options?: { ifRevision?: string }
	): Promise<{ revision: string; superseded?: false } | { revision: null; superseded: true }>;
	remove(key: string, options?: { ifRevision?: string }): Promise<{ revision: string }>;
}
```

- `revision` は書き込みのたびに変わる、中身の決まっていない文字列。何も無いときは `"0"`
  （`UI_SETTING_ABSENT_REVISION`）。大小を比べない。`ifRevision` に返すだけにする。
- `ifRevision` を省いた書き込みは無条件（最後の書き込みが勝つ）。付けると、保存されている revision が同じ間だけ書く
  （`"0"` は「まだ無いこと」）。合わなければ `ProviderError`（`kind: 'conflict'`）で reject し、
  `uiSettingConflict(error)` が今の `{ value, revision }` を返す（`conflict` でなければ `null`）。
- **書き込みの直列化（Tauri・HTTP、#707）**: 同じキーの書き込みは同時に 1 つだけ送り、残りは受け付けた順に送る。
  - 待っている**無条件の `set`** は、次に来た無条件の書き込み（`set` か `remove`）に置き換えられる。置き換えられた値は
    送られず、その `set` は `{ revision: null, superseded: true }` で resolve する（「保存された」ではなく「送っていない」。
    結果は後の書き込みが持つ）。
  - **条件付きの書き込みは置き換えられない**（置き換えもしない）。必ず送り、サーバーの答えだけで決着する。
    `remove` も置き換えられない。
  - 受け付けた後にセッションが替わった書き込みは送らず、`unauthorized` で reject する。
  - `get` は、そのキーの書き込みが終わるのを待ってから読む。`get` 自体はセッションを見ない（送る時点のセッションで読む）。
    読んだ値を後の書き込みに持ち込むときは、`sessionGuard?.()`（今のセッションを覚え、「まだ同じか」を返す関数を返す。
    Tauri・HTTP の実装が持つ）で間の切り替えを確かめる。`updateUiSetting` はこれを行う。
- **`createLocalUiSettings` とタブ**: 書き込みは Web Locks API（`navigator.locks`）のロックの下で、判定と書き込みをまとめて行う。
  Web Locks API の無い環境（secure context でないページ・古いブラウザー）では、条件付きの書き込みは同じ文書の中だけで確かで、
  タブをまたいだ上書きの防止には使えない。ロックの仕組みはあるのに取れなかったときは、書かずに `storage` のエラーで断る。

### 別のタブの変更を上書きしない: `updateUiSetting`

```ts
import { updateUiSetting } from '@banto/admin-core';

const { value, revision } = await updateUiSetting(provider, 'items.pinned', (current) => {
	const pinned: string[] = current === null ? [] : JSON.parse(current);
	return pinned.includes(id) ? (current as string) : JSON.stringify([...pinned, id]);
});
```

読む → `apply(今の値)` → 条件付きで書く → `conflict` なら返ってきた今の値に当て直す、を繰り返す
（条件付きの書き込みは既定で 5 回まで。`{ maxAttempts }`。使い切ったら最後のエラーで reject）。
`apply` が渡された値をそのまま返したら、書かずに終える。

**`apply` は冪等であること**（契約）: 自分の結果にもう一度当てても、同じ値になること（キーの上書き・集合への追加・
欄の置き換え。「1 増やす」「末尾へ足す」は冪等ではない）。理由:

- 応答だけが失われた書き込み（通信の失敗・5xx）は、**同じ PUT を送り直さない**。読み直して、値が送ったものと同じなら
  成功として終える（以後の revision は読み直したもの）。違えば、その値に `apply` を当て直す。このとき、自分の書き込みが
  既に入り、その上に別のタブが書いた値に当たることがある。
- `conflict` の後も、今の値に当て直す。

冪等にできない変更は、値の中に操作の id を持って、`apply` の中で重複を落とす（サーバーに操作の記録は無い）。
断られた書き込み（`validation`・`unauthorized`・`forbidden` など）と、読み取りの失敗は、すぐ reject する。

1 回の更新は、始めたときのセッションのもの。読み取り・書き込み・読み直しのどれを待っている間でも、セッションが替わったら
`unauthorized` で止まる（前のアカウントで読んだ値を、次のアカウントの設定に当てない・書かない・返さない。`"0"` はどの
アカウントでも同じ revision なので、条件だけでは止まらない）。前のセッションで既に送った書き込みは、そのセッションの値として
入っていることがある。

## 設定の下書き → 反映 → 元に戻す（`ConfigDraftsProvider`）

Issue #938（[設計書](../../docs/design/config-draft-publish-design.md) §4.11・§5）。サーバーの `/api/config/*`
（`banto_server::routes::config_drafts_router`）を 1 対 1 で呼ぶ**薄い読み口**で、状態は持たない
（キャッシュ・ロックの延長の timer・キューは無い）。`createHttpConfigDrafts({ getToken, baseUrl?, fetchFn? })`
（REST）と `createTauriConfigDrafts({ invoke })`（`config_*` のコマンド。コマンドを配線したアプリだけで動く）。
値は `unknown`（アプリが自分の対象の形を知っている）、revision は不透明な文字列で、`if…` に返すだけ。

```ts
const configs = createHttpConfigDrafts({ getToken: () => auth.getToken() });

const lock = await configs.lockAcquire('site'); // { lease, expiresAtMs, .. }
const saved = await configs.draftPut('site', {
	value: next,
	ifRevision: state.draft?.revision ?? CONFIG_DRAFT_ABSENT_REVISION, // 最初の保存は "0"
	ifPublishedRevision: state.published.revision // 最初の保存だけ必須
});
if (saved.validation.length === 0) {
	await configs.publish('site', { ifDraftRevision: saved.revision, comment: '閾値を上げた' });
}
await configs.lockRelease('site', lock.lease);
```

- 口: `list` / `get` / `diff(target, { toVersion? })` / `historyList(target, { before?, limit? })` / `historyGet` /
  `lockAcquire` / `lockExtend` / `lockRelease` / `draftPut` / `draftRebase` / `draftDiscard` / `publish` / `revert` / `unlock`。
  `lockRelease` と `unlock` は本文なし（204）で、`void` を返す。lease を使うのは `lockExtend`・`lockRelease`（自分のロック）と
  `unlock` の `ifLease`（画面で見たほかの人のロック）。
  lease は「どの取得か」の識別子で、権限でも持ち主の証明でもない（サーバーは持ち主と lease を別々に確かめる）。`get` の `lock`・`list` の
  各行の `lock` は、ほかの人の有効なロックでも lease を含む（`unlock` の `ifLease` に渡す）。409 の `current.lock` だけは lease を含まない。
  `draftPut` などの本文を JSON にできない値（`bigint` など）は、送らずに `bad_request`（手元の入力のエラー）で拒む。`isNetworkError` は偽。
- **保存の検証の失敗はエラーではない**: `draftPut` / `draftRebase` の結果の `validation`（空なら反映できる）で見る。
- **衝突**は `conflict`（409）。`configDraftConflict(error)` が理由ごとの型で取り出す（衝突でなければ `null`）:
  `stale_base`（差分を見せて `draftRebase`）・`draft_changed`（読み直し。`draft` は今の下書きか `null`）・
  `published_changed`（読み直し）・`lock_held`（`lock.holderName` を出す）・`lock_required`（ロックを取り直す。延長の再試行はしない）。
- 差分・履歴の `changes` は監査と同じ形（パスは JSON Pointer、秘密は `masked`）。テンプレート由来のアプリは
  `src/lib/resource/AuditChanges.svelte` に渡せる。
- ロックの延長（期限の 1/3 ごと）と、`resource_changed` の `config:<対象>`（本番が変わった）・`config-draft:<対象>`
  （下書き・ロックが変わった）での読み直しは、画面の側で行う。
- 同梱の demo 実装は無い（本番のサーバーが無いと意味を持たないため）。

## UI 設定の現在値と保存済みの値を分ける（`createSavedSetting`）

`UiSettingsProvider`（Local / Tauri / HTTP）の上に乗る helper。provider は置き換えない
（shared-primitives-upstream-plan §3.4）。書き込みは既定で無条件（`merge` を渡したときだけ revision で条件付きにする）。「今編集している値（`current`）」と「保存に成功した最後の値
（`saved`）」を分け、保存が失敗しても編集中の値と前の保存値を守る。通知の文言・適用対象・標準値は
アプリの責務（`error` / `save()` の結果を見て出す）。

```ts
import { createSavedSetting } from '@banto/admin-core';

const layout = createSavedSetting({
	provider: uiSettingsProvider,
	key: 'dashboard.floating',
	parse: (raw) => parseLayout(raw), // 破損・未知の version は undefined（throw でもよい）
	serialize: (value) => JSON.stringify(value), // 同じ値は同じ文字列（dirty の判定に使う）
	fallback: () => DEFAULT_LAYOUT, // 保存値が無い・壊れているときの標準値
	mode: 'explicit' // 'immediate' なら set() のたびに送る
});

const result = await layout.load(); // 'loaded' | 'missing' | 'invalid' | 'failed' | 'stale'
if (result === 'invalid') toast(m.settings_reset_to_default()); // 文言はアプリ

layout.set(next); // current を変える（explicit では送らない）
if (!(await layout.save())) toast(m.settings_save_failed()); // layout.error に ProviderError など
layout.revert(); // current を saved へ（無ければ標準値へ）。保存はしない
layout.resetToDefault(); // current を標準値へ。保存はしない（残すなら save()）
onDestroy(() => layout.dispose());
```

- `current` / `saved` / `saving` / `loading` / `error` / `dirty` は reactive。`saved` は provider の
  `set` が成功した後だけ、**実際に送った snapshot** に変わる。保存中の編集は保存済みにならず `dirty` のまま。
- **並行保存の契約**: 送信は同時に 1 つだけ（直列）。送信中の `save()`・即時保存の `set()` は後続を 1 つだけ
  待たせ、待っている `save()` は全部その結果を共有する（合流）。待たせた分の snapshot は**送り始める時点**の
  `current`（最新）。失敗しても後続は送る（最新の値での再送になる）。`save()` は reject せず、失敗は
  `false` と `error`。`dirty` でなくても送る（`'invalid'` の保存値を明示保存で上書きできる）。
- `load()` は読み込み中の編集を上書きしない（保存値は `saved` に入る）。新しい `load()`・保存・`dispose()` で
  古い読み込みの結果は捨てる（`'stale'`）。古い応答の破棄は `createRequestOwner` で行う。
- 破損・未知の version は `parse` に任せる（`'invalid'` で `current` は `fallback()`、例外は外へ出さない）。
- **再送（`retry`、既定は無効。`retry: {}` で有効）**: 「一時的な失敗」だけ、同じ snapshot を間隔を延ばしながら送り直す（計 3 回・待ちは 500ms →
  1s、上限 5s）。無条件の書き込みの再送は古い snapshot の繰り返しなので、別のタブが後から保存した値を上書きしうる（`merge` を渡せば条件付きになる）。既定の「一時的」は `isNetworkError`（サーバーに届かない・タイムアウト）だけ。サーバーの 4xx/5xx、Tauri の
  失敗、`conflict` は送り直さない（Tauri は一時的かどうかを見分けられず、5xx は繰り返して無害とは限らない）。見分け方は
  `retry: { isTransient }` で差し替える（投げれば「一時的でない」）。送り始めたときのセッション（`provider.sessionGuard()`）が待ちの間に
  替われば、送らずに `unauthorized` で止める（別のアカウントの設定に書かない）。待っている間に `save()` が来たら、待ちを
  打ち切って最新の値をすぐ送る。
- **`merge`（競合の解決）**: `merge: (server, current) => T` を渡すと、書き込みが `ifRevision` つきになる（直近の `load()`・書き込みの
  revision を使う。読んでいなければ `"0"`＝「何も無いときだけ」なので、既にある値は黙って上書きされず、`merge` に渡る）。
  `conflict` になったら、今の保存値を `parse` して `merge(server, current)` を呼び（`current` は送信を始めた時点の編集。競合が続いても、前回の統合結果ではなく元の編集）、結果を返ってきた revision で書く
  （最大 `MAX_CONFLICT_ATTEMPTS` = 5 回）。壊れた値・消された値は `merge` せず snapshot をそのまま書く。保存後、保存中に編集していなければ
  `current` も統合後の値になる。`merge` は何度も呼ばれうるので純粋に保つ。投げれば保存は失敗（`error` にその例外）。
  応答だけが失われた書き込みの送り直しは `conflict`（保存値が送った値と同じ）になり、「保存された」と数える。
- **`onSettled`**: 送信が終わるたび（再送のあと・状態の更新のあと）に `{ ok, value, error, attempts }` で呼ぶ。rune の外
  （通知・ログ）へ結果を渡す口。`dispose()` 後は呼ばない。投げても握りつぶす。中から `save()` / `set()` しても、後続と重ならず待ち行列に入る。
- セッション: 待ち行列の後続は、受理したときのセッションに紐づく（替わっていれば送らず `unauthorized`）。保存の成功・`load()` の結果も、
  セッションが替わっていれば反映しない。
- 即時保存のテーマ設定など既存の画面は載せ替えていない。

## 切断を見分ける（`isNetworkError`・`createConnectionMonitor`）

LAN のブラウザ（`server` モード）でサーバーに届かないことを、フロントだけで判定する（#637。Tauri の
`invoke` は切れないので作らない。どのモードで作るかは呼び出し側が決める）。

- `isNetworkError(e)`: `fetch` の reject かタイムアウトなら true（`e.networkFailure` が `'network'` か
  `'timeout'`）。4xx/5xx（サーバーの応答）と、呼び出し側が自分で中断した要求は false。`ErrorBody` の
  kind は増やしていない（`{ kind: 'other' }` のまま）。
- HTTP のデータ要求は既定 20 秒（`timeoutMs`、本文の読み込みまで含む、`0` で無効）で打ち切る。SSE には効かない。

```ts
import {
	connectEvents,
	createConnectionMonitor,
	createHttpAuthProvider,
	createHttpDataProvider,
	createSseEventProvider,
	invalidateAll
} from '@banto/admin-core';

const connection = createConnectionMonitor();
const auth = createHttpAuthProvider({ onRequestResult: connection.reportRequest });
createHttpDataProvider({ getToken: auth.getToken, onRequestResult: connection.reportRequest });
connectEvents(createSseEventProvider({ getToken: auth.getToken }), { connection });

connection.status; // 'online' | 'reconnecting' | 'offline'（reactive）
connection.onRecovered(() => invalidateAll()); // 切断から戻ったとき 1 回
```

- 切断（`reconnecting`）: 開いていた SSE を失った、またはネットワーク失敗が 2 回続いた（`failureThreshold`）。
  `offline`: ブラウザの `offline` イベント（起動時の `navigator.onLine === false` も）。
- 復帰: サーバーの応答（状態コードは問わない）か SSE の再接続。`online` イベントだけでは戻らない。
  古い要求の結果（最後の反対向きの証拠より前に送った要求）は捨てる。判定は純関数
  `nextConnectionState`・`connectionStatusOf`。
- 自分では再接続もポーリングもしない（SSE の再接続・セッション確認のバックオフ・利用者の操作で戻る）。
- SSE の再接続は `connectEvents` が既に `invalidateAll()` するので、`onRecovered` で読み直すと二重になりうる。

## アプリ独自の SSE を読む（`createSseStream`）

`/api/events`（変更の知らせ）とは別に、アプリが自分で出す配信（現在値など。server 側は
`banto_server::sse` の `sse_response`、#935）を読む汎用の読み口（#936。
[設計書 §5](../../docs/design/sse-stream-design.md)）。つなぎ直し・401・token の消去と入れ替わりの規則は
`createSseEventProvider` と同じもの（`createSseEventProvider` はこの上に載っている）。

```ts
import { createSseStream, sessionStreamHooks } from '@banto/admin-core';

type Reading = { value: number; at: number }; // at = 作る側が入れた時刻（印）

const stop = createSseStream<Reading>({
	path: '/api/app/values', // token などの秘密を query に載せない
	getToken: auth.getToken,
	parse: (data, event) => (event === 'reading' ? (JSON.parse(data) as Reading) : null),
	onEvent: (reading) => show(reading),
	onSessionChange: () => clearShown(), // 前のセッションの値を消す
	onForbidden: () => clearShown(), // 見る権限が外れた値を消す
	forbiddenRetryDelayMs: 30_000,
	staleAfterMs: 15_000, // 作る側の周期の 3 倍ほど
	valueStamp: (reading) => reading.at,
	onStale: (stale) => markStale(stale),
	...sessionStreamHooks() // 401・消えた token をセッションの制御へ
});
// 画面を離れるとき: stop()
```

- **前のセッションの値を次のセッションに渡さない。** 応答・フレームを受け取るたび（1 回の読み取りに複数の値が
  あれば値ごと）に「止められていない・自分の試行・token が同じ」を照合し、違えば捨てる。遅れて届いた 401 は
  いまの token のものとして扱わない（`onUnauthorized` を呼ばない）。
- **`onSessionChange`**（401・token が消えた・別の token になった。変わるたびに 1 回、次のセッションの最初の
  `onEvent` より前）と **`onForbidden`**（同じ token のまま 403。断られた状態に入るたびに 1 回）では、
  呼ぶ側が**この配信から受けて表示・保持している値を消す**。読み口が止められるのは「これから届く値」だけで、
  もう画面に出ている値は消せない。権限つきの配信を `onForbidden` なしで読まない。権限が戻れば値は `onEvent` に届き直す。
- **`onStale`** は「通信が戻った」と「値が新しくなった」を分ける。`valueStamp` を渡すと、印が前（同じ `event` 名）と
  変わった値だけを新しい値と数えるので、作る側が止まったままつなぎ直して同じ値が送り直されても解けない。
  渡さないときの `onStale` は**受信が止まったこと**だけの指標（送り直しで解ける）。時計は切断・セッションの
  切り替え・403 でも止めない。作った後の最初の 1 件は比べる印が無いので新しいと数える。
- `parse` が `null` を返す・例外を投げた 1 件は捨てる（接続は保つ）。`event:` の名前は `parse` の第 2 引数
  （`createSseMessageParser` が `{ data, event? }` を返す。`createSseParser` の形は変わらない）。
- 文言は持たない（「配信が止まった」「権限が無い」の表示はアプリの Paraglide のキー）。`getSessionController` も
  `createConnectionMonitor` も知らない。`/api/events` を開かない画面では `sessionStreamHooks()` を**必ず**渡す
  （渡さないと失効に気づかない。`/api/events` と並べて渡してもよい: 同じ失効を 2 本が知らせると、先の確かめを
  中断して確かめ直すので、同時に走る確かめは 1 件・セッションの終わりは 1 回。確かめの要求そのものは配信の本数まで
  続けて出る）。切断の帯は `/api/events` の 1 本に任せ、アプリの配信からは既定では知らせない。
- `path` は `/` 1 つで始まり、`baseUrl + path` を URL として解決した先が `baseUrl`（空ならページ）の origin に
  留まるもの以外は `TypeError`（要求を 1 つも出さない。`Authorization` を別のホストへ送らない。タブ・改行を挟んで
  `//host` になる path もここで断る）。`fetchFn` には、確かめた解決後の絶対 URL を渡す（`<base href>` で解決し直させない）。
  origin を取れないページ（`location.origin` が `"null"`）では、絶対 URL の `baseUrl` が要る（無ければ `TypeError`）。
- `parse`・`valueStamp`・`onEvent`・各フックの中で配信を止める・ログインし直す・ログアウトするのは構わない。
  読み口は呼ぶ側のコードから戻るたびに照合し直し、旧いセッションの分は値・印・鮮度の時計・`onUnauthorized` を
  それ以上進めずに、いまの token で開き直す。配信が終わった時点で token が変わっていれば、そこで `onSessionChange` を呼ぶ。

## トークンを web storage に置かない（`createHttpAuthProvider` の `storage: 'memory'`）

`createHttpAuthProvider` は、既定（`storage: 'web'`）ではトークンを `sessionStorage`（Remember me のときは
`localStorage`）の `storageKey`（既定 `banto.auth.token`）に置く。同じオリジンに複数のアプリを置く配信
（GitHub Pages のデモなど）では、アプリどうしでこのキーが重なる。`storage: 'memory'` を渡すと、トークンを
provider の中だけに持つ（#838）。

```ts
const auth = createHttpAuthProvider({ storage: 'memory' });
```

- `localStorage`・`sessionStorage` を読まず、書かない。`window` の `storage` イベントも購読しない。`storageKey` は使わない。
- トークンは再読み込みで消える（もう一度ログインする）。ほかのタブとは共有しない。同じ文書の中では、
  `credentialRevision()`・`onCredentialChanged`・書き込みの追い越しの防止は `'web'` と同じに働く。
- `login({ ..., remember: true })` はエラーにしないが、覚えない。サーバーへ送る本文も `remember: false` にする
  （再読み込みで手元から消えるトークンに、長い期限のセッションをサーバーへ残さない）。ログイン画面から
  「ログイン状態を保持」のチェックを外すのはアプリの側。
- 選べるのは `'web'` と `'memory'` だけ（保存先の実装は渡せない。ほかの値は例外）。
- 変わるのはトークンの置き場所だけ。同じオリジンのほかのキー（`createLocalUiSettings` の `banto.ui.*`、
  テーマ、一覧の表示状態など）はそのまま。`createLocalUiSettings` には `storage`（`Storage`）を渡せる。
- Tauri の provider（`createTauriAuthProvider`）には対の口が無い（web storage にトークンを持たないため）。

## パネルの窓へログインのセッションを渡す（`sharePanelSession`・`createPanelSessionAuthProvider`）

`banto-tauri-panel` が開くパネルの窓は別の文書で、HTTP の origin を読む窓（メインの窓が実行時に決まる origin へ
navigate するシェル、`url_on_main_origin`）は IPC を持たず、`sessionStorage` も自分のもの（空）になる。メインの窓の
トークンは届かないので、何もしないと常に「ログインが必要」になる（#1128）。この口は、同じ origin の
`BroadcastChannel` を通して、**そのパネルの窓を開いたメインの窓から、その窓にだけ**セッションを渡す
（設計: [docs/design/panel-session-design.md](../../docs/design/panel-session-design.md)）。

**既定では何もしない。** 使うのは「HTTP の provider で動くデスクトップのシェル ＋ `banto-tauri-panel` の pop-out」
だけで、admin-template は配線していない（Tauri 版のパネルの窓は IPC でセッションを共有し、ブラウザには pop-out が
無いので、使う場面が無い）。`banto-tauri-panel` は `open` の `fragment` を受ける版が要る。

```ts
// メインの窓（パネルの窓では呼ばない）
const authProvider = createHttpAuthProvider();
initBanto({ authProvider /* ... */ });
const share = sharePanelSession({
	authProvider,
	sessionController: getSessionController(),
	// 任意: メインの窓を再読み込みしても、開いているパネルの窓へ答え続ける。
	// sessionStorage に置く（localStorage には置かない）
	ticketStorage: {
		load: () => JSON.parse(sessionStorage.getItem('myapp.panel-tickets') ?? '{}'),
		save: (tickets) => sessionStorage.setItem('myapp.panel-tickets', JSON.stringify(tickets))
	}
});
// pop-out のたびに、その窓のための切符を出して URL の fragment で渡す
const popOut = createPanelPopOut({ isTauri, invoke, listen, restore, session: share });

// パネルの窓（ルート panel/{id}）
const authProvider = createPanelSessionAuthProvider({
	panelId, // ルートの {id}
	ticket: panelSessionTicketFromFragment(location.hash) // 切符が無ければ誰にも頼まない
});
initBanto({ authProvider /* ... */ });
// データ・SSE の provider には、今までどおり getToken: authProvider.getToken を渡す
```

- **前提: その origin のすべてのページがアプリ自身のものであること。** `BroadcastChannel` は同じ origin（同じブラウザの
  プロファイル）のすべての文書に届くので、同じ origin のスクリプトは切符もトークンも聞ける。同じ origin に
  ほかのアプリや信頼できないページがある配信（GitHub Pages のデモなど）では使わない。同じ origin に自分のアプリを
  複数置くときは `channelName` をアプリごとに変える（取り違えを防ぐだけで、聞かれることは防げない）。
- **答えるのは、そのパネルを開いた窓だけ。** `sharePanelSession` を呼んだだけでは何も答えない。`admit(panelId)`
  （`createPanelPopOut` の `session` が pop-out のたびに呼ぶ）が、その窓のための**切符**（128 bit の乱数）を出し、
  plugin が窓の URL の fragment（`#panel-session=<切符>`）に載せる。メインの窓は、自分が出した（パネルの id、切符）の
  組を見せた頼みにだけ答える。手で開いた `/panel/{id}`・ほかの窓が開いたパネル・古い切符には黙る。
  切符は認証情報ではない（サーバーは知らない）が、開いた元との結びつけなので、`localStorage` には置かない。
- **パネルは乗り換えない。** パネルが受け取るのは、自分の切符が載った答え（= 開いた窓の答え）だけ。同じブラウザに
  ほかのログイン済みのタブ・窓があっても（別のアカウントでも）、そのセッションでは表示しない。開いた窓が
  ログアウトした・閉じた・黙ったら「ログインが必要」になり、**その窓**がログインし直すまで戻らない。
- **開いた窓がログインし直すと、パネルはその新しいセッションを受け取る**（別の利用者でも）。パネルの
  `SessionController` の `generation` が変わるので、**パネルの画面は、データを `generation` ごとに作り直す**
  （前の利用者のデータを新しいセッションの下で描かない。テンプレートの `routes/panel/[id]` の `sessionData.ts`）。
- **パネルの窓はトークンをメモリだけに持つ**（`storage: 'memory'` と同じ。`localStorage`・`sessionStorage` を読まず、
  書かない）。受け取ったトークンは、自分の `GET /api/auth/identity` で確かめる。
- **応答待ち**: パネルの provider は作られたときに頼み、`resolve()` は最初の応答を最長 `requestTimeoutMs`（既定
  1.5 秒）待つ。応答が無ければログインしていない扱い（`none`）。開いた窓がログインしていなければ、待たずに `none`。
- **追従**: 開いた窓のログアウト・失効・トークンの差し替えは、そのたびにパネルへ知らせる（パネルの
  `onCredentialChanged` → `SessionController` が確かめ直す）。窓が閉じるとき（`pagehide`）も知らせ、
  知らせずに消えたときのために、パネルは `heartbeatMs`（既定 5 秒）ごとに頼み直して、`livenessTimeoutMs`（既定
  15 秒）聞こえなければトークンを捨てる。`sessionController` を渡すと、失効（`resolve()` が `401` で捨てた
  トークン）をすぐ知らせる。
- **パネルの画面は controller の snapshot に従う形にする**（最初の答えを持ち続けない）。
- **メインの窓の再読み込み**: 切符はメインの文書のメモリにある。`ticketStorage`（メインの窓の `sessionStorage`）を
  渡すと、再読み込みの後も開いているパネルの窓へ答える。渡さないと、そのパネルの窓は閉じて開き直すまで
  「ログインが必要」のまま。
- 切符の寿命は窓が開いている間: パネルがドックへ戻ると `revoke` され、次の pop-out は新しい切符になる。
  `createPanelPopOut` を使わずに `openPanelWindow` で開くなら、`fragment: (id) => panelSessionFragment(share.admit(id))`
  を渡し、窓が閉じたら `share.revoke(id)` を呼ぶ。
- パネルの provider の `login`・`enterGrant`・`changePassword` は断る。`logout` は自分の写しを捨てるだけで、
  サーバーへは送らない（セッションを終わらせるのはメインの窓）。`dispose()` で頼むのをやめる。
- `BroadcastChannel` が無い環境では、共有は何もせず（`admit` は `undefined`）、パネルは待たずに `none` になる。
  `createChannel` で経路を差し替えられる（試験など）。
- IPC を持つ窓（Tauri 自身の origin を読むパネルの窓）には要らない: `createTauriAuthProvider` は、プロセスに
  1 つのセッションを窓の間で共有する。

## 発行元の管理の口（`createHttpIssuerAdmin`・`createTauriIssuerAdmin`、Issue #1195 段 B5b）

複数のアプリで利用者を共有する発行元（ADR-0042）の管理者の口のうち、**届いた権限を利用者に付け外しする**ものの呼び出し。
`IssuerAdminClient` は 3 つ: `listApps()`（`GET /api/identity/apps`）、`appPermissions(aud)`
（`GET /api/identity/apps/{aud}/permissions`）、`setAccountPermissions(id, {kind, permissions, version})`
（`PUT /api/identity/accounts/{id}/permissions`。`kind` の権限だけを入れ替え、ほかの種類は残す。`version` は必須）。

```ts
const client = createHttpIssuerAdmin({ getToken: () => auth.getToken() }); // fetch・baseUrl も渡せる
// Tauri: banto には発行元のコマンドが無い。下流が IssuerAdmin のメソッドを呼ぶコマンドを作る
const tauri = createTauriIssuerAdmin({ invoke, commands: { listApps: 'my_apps_list' } });
```

- 失敗は `ProviderError`（`422` `validation`＝欄 `permissions`・登録の無い種類は欄 `kind`、`409` `conflict`＝利用者の `version` の
  食い違い、`403` `forbidden`）。画面の部品は `@banto/forms` の `AppPermissionsField`。
- Tauri のコマンドの既定名は `identity_apps_list`・`identity_app_permissions`（引数 `aud`）・
  `identity_account_permissions_set`（引数 `id`・`kind`・`permissions`・`version`）。`DEFAULT_ISSUER_ADMIN_COMMANDS`。

## 参加のアプリの画面が読む値（`errorKind`・`userManagement`・`createIdentityLinkMonitor`、Issue #1195 段 B5c）

利用者を発行元と共有する参加のアプリ（ADR-0042）の画面が読む 3 つ。画面の部品は `@banto/ui` の
`UserManagementNotice`・`IdentityLoginNotice`（`identityLoginText`）・`IdentityLinkBanner`。

- **ログインの結果の `errorKind`**（`AuthOperationResult`）: 参加のアプリのログインの 503 の `kind`
  （`identity_unreachable`＝発行元に届かない、`identity_unverified`＝応答を確かめられない）。ほかの失敗
  （パスワードの間違い・ロック・自前のアカウントの 503）には付かない。`error` は今までどおりサーバーの文言。
- **`status()` の `userManagement`**（`{ name, url? }`）: 参加のアプリが管理先を設定したときだけ。`url` は、資格を
  含まない `http(s)` のときだけ残す（`parseUserManagement`）。
- **`authProvider.identityLink()`**（HTTP の provider だけ）: `GET /api/auth/identity` の `identityLink` を 1 回読む。
  `none`（セッションなし・参加のセッションでない）・`verified`・`unreachable`（`verifiedSecondsAgo` つき）・
  `unverified`（503 と `identity_unverified`）。読めなかったとき・途中でトークンが替わったときは reject する。
  トークンは消さない（セッションの終わりを決めるのは `resolve` のまま）。要求は本文の読み込みまで期限つき
  （`createHttpAuthProvider({ identityLinkTimeoutMs })`、既定 55 秒。`<= 0` で切る）で、`{ signal }` を渡すと
  その中断も `fetch` まで届く。
- **`createIdentityLinkMonitor({ read, sessionChanged?, intervalMs?, timeoutMs?, page? })`**: 上を読み直して `status`・
  `verifiedAt`（どちらもリアクティブ）を持つ。`start()`・`stop()`・`reset()`・`refresh()`。

読み直しの規則（`tests/identityLinkMonitor.test.ts` で固定）:

- `start()` で 1 回。その後は、前の読み取りが終わってから `intervalMs`（既定 60 秒＝参加の見直しの既定の間隔）で
  次の読み取りが「期限」になる。期限の読み取りは、**タブが見えていて、前の読み取りの後に利用者の操作（キー・
  ポインター・タブへ戻る）があったときだけ**走る。無ければ、次の操作まで待つ。隠れたタブ・放置されたタブは何も
  送らない（`GET /api/auth/identity` はセッションの無操作の期限を延ばすので、タイマーだけでセッションを生かし
  続けない）。
- 読み取りは同時に 1 つ。`refresh()`（画面の移動・再試行のボタン）は間隔を待たずに読む。
- 1 回の読み取りには期限がある（`timeoutMs`、既定 50 秒、下限 1 秒）。止まった読み取りは中断して（`read` に
  渡した `signal`。自分で書いた読み手も、この signal で要求を止める）失敗の扱いにする: 表示は直前のまま、次の
  読み取りはいつもどおり `intervalMs` 後が期限、待っていた `refresh()` はその場で 1 回読む。遅れて届いた応答は
  捨てる。期限が切れることは利用者の操作ではないので、放置されたタブはその後も何も送らない。
- 失敗した読み取りは表示を変えない（サーバーに届かないことは `createConnectionMonitor` が伝える）。
- `reset()`（`sessionChanged` に `authProvider.onCredentialChanged` を渡すと、ログアウト・ログイン・別のタブの
  変更で呼ばれる）は世代を進める: 表示をすぐ消し、途中の読み取りを中断し、遅れて届いた古い応答は捨てる。
  `stop()`（アンマウント）も同じで、タイマーとリスナーを全部外す。
- `verifiedAt` は、ブラウザの時計から `verifiedSecondsAgo` を引いた時刻。つながらない間は、5 秒以上動いたときだけ
  置き換える（通信の遅れで表示の分が揺れない）。

Tauri の参加のアプリは、同じ形（`IdentityLinkReading`）を返す `read` を自分のコマンドで渡す。

## 画面側が作る固定文を差し替える（`setAdminCoreMessages`、Issue #1266）

admin-core が自分で作る固定文（権限なし・競合・保存/削除の通知・接続できない・パネルの窓でできない操作など）は、
既定では日本語。表示言語に合わせたいアプリは、provider を作る前に `setAdminCoreMessages` で `() => string` を渡す。
渡さない項目は既定に戻る。渡した関数が例外を投げたときは既定の文を使い、コンソールに警告を出す
（保存や削除の結果は変わらない）。文は使うときに読む。`ProviderError` の文は作った時点の言語で決まる
（表示言語の切り替えは再読み込みを伴うので問題ない）。サーバーが作る文は対象外（ADR-0044）。

```ts
import { setAdminCoreMessages, type AdminCoreMessages } from '@banto/admin-core';

const messages: Required<AdminCoreMessages> = {
	/* 全項目を m['…']() で返す。漏れは型検査で分かる */
};
setAdminCoreMessages(messages);
```

後から足した文は、既存のアプリを型エラーにしないよう任意の `AdminCoreExtraMessages` に分けてある（今は `internalError`。#1328）。
渡さなければ日本語の既定が出るので、多言語のアプリは一緒に渡す。

状態はモジュールのグローバル。試験で差し替えたら `setAdminCoreMessages({})` で戻す。

## 依存

`dependencies`/`peerDependencies` は空。`@banto/*` 間の import もゼロ
（コア → オプションの逆依存禁止、docs/conventions.md §4・§5）。

## 導入方法

npm レジストリには公開していない。モノレポ内では `workspace:*`、
外部リポジトリからは git サブディレクトリ依存で消費する。詳細は
[../../docs/publishing.md](../../docs/publishing.md) を参照。

## 関連ドキュメント

- 本体リポジトリ: https://github.com/tyaro/banto
- 仕様: [docs/ui-framework-spec.md §3](../../docs/ui-framework-spec.md)（フレームワークコア仕様）
