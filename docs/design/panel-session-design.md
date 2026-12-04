# パネルの窓へログインのセッションを渡す 設計書 — Issue #1128

作成日: 2026-12-04
状態: **実装済み（2026-12-04、`@banto/admin-core` の `panelSession.ts` と admin-template の配線）。実機の Tauri（WebView2・WKWebView・webkit2gtk）での確認は未実施（§7）。**
トラック: 保守者向け（トラックA）
関連: Issue #1128（下流 banto-industrial の Hub、tyaro/banto-industrial#1399）、
[ADR-0037](../adr/0037-tauri-panel-plugin.md)（`banto-tauri-panel`）、#838（`createHttpAuthProvider` の `storage: 'memory'`）、
[session-controller-design](session-controller-design.md)（`credentialRevision`・`onCredentialChanged`・stale な答え）、
[ADR-0017](../adr/0017-credential-less-grant.md)（grant もトークンで決まる）、conventions §5 / §6 / §10、
[docs/recipes/panel-windows.md](../recipes/panel-windows.md)

## 1. 困っていること

`banto-tauri-panel` が開くパネルの窓は、メインの窓とは別の文書（別の webview）になる。メインの窓が実行時に
決まる HTTP の origin（ローカルのサービス、`http://127.0.0.1:<port>`）へ navigate するシェル（Hub）では、
パネルの窓もその origin の `/panel/{id}` を読む（`Builder::url_on_main_origin`）。このとき:

- パネルの窓は IPC を持たない（外の origin。capability はメインの窓だけ）。認証は HTTP の provider
  （`createHttpAuthProvider`）になる。
- 既定（`storage: 'web'`）はトークンを `sessionStorage` に置く。`sessionStorage` は窓ごとで、plugin が作った
  新しい webview には引き継がれない（`window.open` と違い、写しも作られない）。
- loopback では「ログインを保持」（`localStorage`）を使わない。ローカル管理モードなどの grant
  （ADR-0017）も、サーバーが出したトークンを同じ場所に持つので同じ。

結果、パネルの窓は常に「ログインが必要」になる。

## 2. 調べたこと

| 問い | 分かったこと |
| --- | --- |
| (a) admin-template のパネルの窓は、どうやってデータを取るか | Tauri 版では **IPC**。`src-tauri/capabilities/default.json` の `windows` が `["main", "panel-*"]` で、パネルの窓も `invoke` を使える。URL は `WebviewUrl::App("panel/{id}")`（Tauri 自身の origin）なので `isTauri()` が真になり、`createTauriAuthProvider` が選ばれる。セッションは Rust のプロセスに 1 つ（session slot）で、窓をまたいで同じ。**admin-template の Tauri 版は、この問題を持たない**（Issue の「同じことが起きるはず」は当たらない）。HTTP の provider でパネルのルートを読むのは、(1) Hub の形のシェル、(2) ブラウザで `/panel/{id}` を別のタブに開いたとき（pop-out のボタンはブラウザには出ないので、URL を直接開いた場合だけ）。 |
| (b) メインの窓とパネルの窓は同じ origin か | 同じ。admin-template は両方とも Tauri 自身の origin（`WebviewUrl::App`）。Hub は `url_on_main_origin` で、**メインの窓の今の URL の path だけを差し替える**（`main_origin_url`）ので、作りとして同じ origin になる。同じアプリの webview は同じブラウザのプロファイル（WebView2 の user data folder、WKWebView の既定の data store、webkit2gtk の WebContext）を共有するので、同じ origin の `BroadcastChannel` は窓をまたいで届く（仕様上。実機は §7）。 |
| (c) 既存の auth provider の構造 | `createHttpAuthProvider` はトークンの置き場所を閉じた選択（`'web'` / `'memory'`、#838）で持ち、外から差し替える口は無い。トークンが変わるたびに `credentialRevision()` が進み、`onCredentialChanged` で `SessionController` へ知らせる（別のタブの `storage` イベントも同じ経路）。`resolve()` は持っているトークンを `GET /api/auth/identity` で確かめ、`401` ならそのトークンを捨てる（**この「捨てた」は `onCredentialChanged` では知らせず、答えに載せる**）。問い合わせの間にトークンが変わったら `StaleAnswerError` で「聞き直し」になる。ログアウトは `POST /api/auth/logout` の後にトークンを消して知らせる。 |

## 3. 案の比較と選んだ案

### 3.1 案 1: 同じ origin の `BroadcastChannel` で渡す（採用）

パネルの窓が「セッションをください」と頼み、ログイン中のメインの窓がトークンを返す。パネルの窓は
`storage: 'memory'` の provider で持つ。メインのログアウト・トークンの差し替え・失効も同じ経路で知らせる。

- サーバー・Rust・plugin に手を入れない（フロントの `@banto/admin-core` だけ）。下流のサーバー（Hub の
  ローカルのサービス）も変えなくてよい。
- 渡した後の追従（ログアウト・差し替え・メインが閉じた）を、同じ経路でそのまま扱える。
- 既存の「別のタブがトークンを変えた」（`storage` イベント → `onCredentialChanged`）と同じ形に乗るので、
  `SessionController` の側は何も変えない。

### 3.2 案 2: サーバーが短命・一回限りの引き継ぎの印を出す（不採用）

メインの窓がサーバーから引き継ぎの印をもらい、パネルの窓の URL の fragment で渡して、パネルの窓がトークンと
交換する。

- 利点: 印は 1 つの窓にだけ届く（同じ origin のほかの文書に流れない）。
- 欠点:
  - サーバーに認証の口が 2 つ増える（発行・交換）。REST と Tauri の対称（conventions §1）、スロットル、監査、
    期限・一回限りの管理が要る。`banto-server` の認証の口を使わない下流のサーバーは、同じ口を自分で実装しないと
    使えない。
  - 渡すには、メインの窓 → plugin の `open` → 窓の URL、と印を運ぶ引数が要る（`banto-tauri-panel` の `open` と
    `url` hook の形が変わる）。
  - 渡した**後**が残る。メインのログアウトをパネルへ知らせる経路が別に要る（同じトークンを渡すならサーバー側で
    失効するが、パネルの画面は次の要求の `401` まで気づかない。別のセッションを発行するなら、メインのログアウトと
    一緒に失効させる親子の管理が要る）。差し替え・メインが閉じた、も同じ。結局、窓の間の知らせが要る。
- 安全面の差は、「同じ origin に信頼できない文書があるか」だけで決まる。ある場合、その文書は
  `localStorage`・同じ origin の API・（Remember me のときは）トークンそのものに手が届くので、案 2 でも
  守り切れない。無い場合、案 1 の放送は害にならない。**同じ origin のすべてのページがアプリ自身のもの**、
  という前提（§4.1）は、もともとこのフレームワークの前提（トークンを web storage に置く既定）と同じ。

よって案 1 を選ぶ。案 2 が明らかに安全・単純、とは言えない（サーバーと plugin の口が増え、追従は別に要る）。

## 4. 安全の要件

### 4.1 前提: 同じ origin に信頼できないページが無い

`BroadcastChannel` は、**同じ origin（同じブラウザのプロファイル）のすべての文書・worker** に届く。つまり、同じ
origin のどのスクリプトも、頼む側のふりをしてトークンを受け取れるし、流れているトークンを聞ける。この口は、
**その origin のすべてのページがアプリ自身のもの**であるときだけ使う。

- 同じ origin に複数のアプリを置く配信（GitHub Pages のデモなど、#838）では使わない。使うなら、ほかのアプリも
  同じ信頼の範囲に入ると分かった上で、`channelName` をアプリごとに変える（名前を変えても聞かれることは防げない。
  取り違えを防ぐだけ）。
- 今までとの違い: 既定（`sessionStorage`）のトークンは「その窓の文書」だけが読めた。この口を有効にすると、
  「同じ origin の、同じプロファイルの文書」が読める（`localStorage` に置く Remember me と同じ範囲）。
  サーバーへは送られない（`BroadcastChannel` はブラウザの中だけ）。

### 4.2 満たすこと

| 要件 | どう満たすか |
| --- | --- |
| 応答するのはログイン中のメインの窓だけ。パネルの窓同士は答えない | トークンを送るコードは `sharePanelSession` だけ。パネルの provider（`createPanelSessionAuthProvider`）は `request` しか送らない（`session` を送るコードを持たない）。アプリは `sharePanelSession` をメインの窓でだけ呼ぶ（admin-template はパネルのルートでは呼ばない）。トークンを持たないメインの窓は、宛先の無い頼みに答えない（黙る）。 |
| メッセージの形の検証 | `parsePanelSessionMessage`。印（`banto: 'panel-session'`）・版（`v: 1`）・種類（`request` / `session`）・送り主の id（英数字・`-`・`_` の 8〜64 字）・トークン（`null` か、1〜4096 字の文字列）を確かめ、外れたものは捨てる。余分な項目は読まない。 |
| 応答待ちの timeout と「ログインが必要」への落ち方 | パネルの provider は作られたときに頼み、`resolve()` は最初の応答を **最長 `requestTimeoutMs`（既定 1.5 秒）** 待つ。応答が無ければトークン無し = `none`（サーバーへは問い合わせない）。画面は「ログインが必要です。メインウィンドウでログインしてください」。`BroadcastChannel` が無い環境では待たずに `none`。 |
| 受け取ったトークンを鵜呑みにしない | パネルの窓は、受け取ったトークンを自分の `GET /api/auth/identity` で確かめる（`createHttpAuthProvider` の `resolve()` そのまま）。`401` なら捨てる。権限を決めるのは常にサーバー。 |
| メインがログアウトしたら、パネルは確実にセッションを失う | メインの provider の `onCredentialChanged` で `token: null` を知らせる。パネルはトークンを捨て、`onCredentialChanged` → `SessionController` が `none` を確定する。サーバー側でもトークンは失効している（`POST /api/auth/logout`）ので、知らせが届かなくても次の要求は `401`。 |
| メインが閉じたら、パネルは確実にセッションを失う | (1) メインの `pagehide` で `token: null` を知らせる。(2) 知らせが出せなかったとき（クラッシュなど）のために、パネルは `heartbeatMs`（既定 5 秒）ごとに頼み直し、従っているメインから `livenessTimeoutMs`（既定 15 秒）何も聞こえなければトークンを捨てる。(3) Tauri では、メインの窓を閉じると plugin がパネルの窓も閉じる（ADR-0037）。 |
| 失効（期限切れ・取り消し）の追従 | メインの `resolve()` が `401` でトークンを捨てたことは `onCredentialChanged` に出ない（§2 (c)）ので、`sharePanelSession` に `sessionController` を渡すと、controller の確定のたびに持っているトークンを見直して知らせる。渡さなくても、次の heartbeat の応答（従っているメインは `null` でも答える）で伝わる。パネル自身の要求が `401` になれば、パネルの controller が自分で `none` にする。 |
| トークンの差し替えの追従 | メインのトークンが変わるたびに新しいトークンを知らせる。パネルは持っているトークンを差し替え、`onCredentialChanged` → controller が保留（hold）して確かめ直す。問い合わせの途中で差し替わった答えは stale として捨てる（既存の仕組み）。 |
| パネルの窓にトークンを永続させない | provider の変数だけ（`storage: 'memory'`）。`localStorage`・`sessionStorage` は読まず、書かない（試験で確かめる）。再読み込みで消え、メインにもう一度頼む。 |
| パネルの窓はセッションを作らない・終わらせない | パネルの provider の `login`・`enterGrant`・`changePassword` は断る（サーバーへ送らない）。`logout` は自分の写しを捨てるだけ（サーバーへ送らないので、メインのセッションは残る）。 |

### 4.3 従うメインは 1 つ

ブラウザでは、同じ origin のタブが複数「メイン」になり得る（別々のユーザーでログインしていることもある）。
パネルは**最初に応答したメイン 1 つ**（送り主の id）に従い、従っている間はほかの送り主を無視する。従っているメインが
「セッションが無い」と言うか、聞こえなくなったら、従うのをやめ、次の頼みは宛先なしで出す（ログイン中の別の
メインがいれば、そちらに従う）。Tauri のシェルではメインは 1 つなので、この規則は表に出ない。

### 4.4 自分で手放したトークンは、同じ知らせからは取り直さない

パネルが自分で捨てたトークン（サーバーが `401` を返した、`logout()` を呼んだ）は、メインが同じトークンを
知らせ直しても取り直さない（メインがまだ気づいていない失効を、heartbeat のたびに確かめ直す繰り返しを避ける）。
別のトークンか、メインが一度 `null` を知らせた後の同じトークンは受け取る。

## 5. 口（`@banto/admin-core`）

```ts
// メインの窓
const stop = sharePanelSession({
	authProvider, // createHttpAuthProvider(...)。getToken と onCredentialChanged だけ使う
	sessionController: getSessionController(), // 任意。失効をすぐ知らせる
	channelName, // 任意。既定 'banto.auth.panel-session'
	createChannel // 任意。既定は BroadcastChannel（試験・独自の経路の差し替え）
});

// パネルの窓
const authProvider = createPanelSessionAuthProvider({
	// createHttpAuthProvider の引数（baseUrl・fetchFn・onRequestResult・resolveTimeoutMs）。
	// storage・storageKey は無い（常に memory）
	channelName,
	createChannel,
	requestTimeoutMs, // 既定 1500
	heartbeatMs, // 既定 5000
	livenessTimeoutMs // 既定 15000
});
```

- 置き場所は `packages/admin-core/src/panelSession.ts`。`providers/http.ts` の中に、外へ出さない
  `buildHttpAuthProvider`（`createHttpAuthProvider` ＋ `adoptToken`）を置き、パネルの provider だけがそれを使う。
  `createHttpAuthProvider` の公開の形は変えない（トークンを外から入れる口は公開しない — #838 の「置き場所は
  閉じた選択」を保つ）。
- メッセージは 2 種類だけ:
  - `{ banto: 'panel-session', v: 1, type: 'request', to? }` — パネル → メイン。`to` は従っているメインの id
    （そのメインは、トークンが無くても `null` で答える）。
  - `{ banto: 'panel-session', v: 1, type: 'session', source, token }` — メイン → パネル。`token: null` は
    「セッションが無い」。
- パネルの provider の `resolve()` は、最初の応答（か timeout）を待ってから、持っているトークンを確かめる。
  待っている間にトークンが届いたら `StaleAnswerError`（controller が聞き直す。既存の「問い合わせの途中で資格情報が
  変わった」と同じ扱い）。
- Tauri の provider には対の口が無い（IPC のある窓は、プロセスの session slot を共有するので要らない）。

## 6. admin-template の配線

- `lib/banto/setup.ts` の `server` の枝:
  - **パネルの窓の文書**（`isPanelWindowPath(location.pathname)`。path の末尾が `panel/<id>`）で、**自分の
    web storage にトークンが無い**とき → `createPanelSessionAuthProvider`。自分のトークンがあるとき（ログイン済みの
    タブでルートを開いた、Remember me）は、今までどおり `createHttpAuthProvider`（e2e もこの形）。
  - **それ以外の文書** → `sharePanelSession`（`sessionController` つき）。パネルの窓の文書は、自分のトークンが
    あっても共有しない。
- `routes/panel/[id]/+page.svelte`: 最初の確認の後は controller の snapshot に**従う**（今までは最初の答えを
  持ち続けていた）。メインのログアウトで「ログインが必要」になり、ログインし直すと戻る。Tauri の窓（IPC）には
  窓の間の知らせが無いので、その窓の controller がセッションを確かめ直したとき（要求の失敗など）に従う。
- 文言は既存の `dashboard.panelLoginRequired` / `dashboard.panelChecking` をそのまま使う（新しいキーは無い）。
- `tauri` の枝・`demo` の枝は変えない（conventions §10 の 3 分岐は provider 層の中のまま）。
- scaffold: `routes/panel` は dock を外すプリセットで消える。`setup.ts` の配線は `@banto/admin-core`（コア）だけに
  依存するので残してよい（パネルのルートが無ければ、頼む窓が無いだけ。逆依存は無い — conventions §4）。
- **ブラウザ（LAN 配信）での見え方の変化**: ログイン済みのタブがあるとき、同じブラウザで `/panel/{id}` を別のタブに
  開くと、今までは「ログインが必要」だったのが、そのタブのセッションで表示される（Remember me のときと同じ見え方）。
  トークンはパネルのタブのメモリだけにあり、メインのタブを閉じる・ログアウトすると失う。

## 7. 試験と未検証

- 単体（`packages/admin-core/tests/panelSession.test.ts`）: メッセージの検証、引き渡し、web storage に触れない
  こと、timeout、後からのログイン、差し替え、ログアウト、controller の追従、失効、`pagehide` / `pageshow`、
  メインが黙って消えたときの liveness、従うメインは 1 つ、`401` の取り直しをしない、パネル同士は答えない、
  断る操作、壊れたメッセージ、`dispose`、Node の本物の `BroadcastChannel` での往復。
- admin-template（`lib/banto/setup.test.ts`・`environment.test.ts`）: メインの文書は共有する、トークンの無い
  パネルの文書はパネルの provider になり共有しない、自分のトークンを持つパネルの文書は今までどおりで共有しない。
- **未検証**: 実機の Tauri で、メインの窓とパネルの窓（`url_on_main_origin`）の間を `BroadcastChannel` が届くこと
  （WebView2・WKWebView・webkit2gtk）。仕様上は同じ origin・同じプロファイルで届くが、この開発環境では
  `src-tauri` を動かせない。届かない環境では、パネルは timeout の後「ログインが必要」になる（今までと同じ見え方に
  落ちるだけで、トークンが漏れる方向には倒れない）。Hub の側（tyaro/banto-industrial#1399）で実機を確かめる。
