# パネルの窓へログインのセッションを渡す 設計書 — Issue #1128

作成日: 2026-12-04
状態: **実装済み（2026-12-04、`@banto/admin-core` の `panelSession.ts`・`panelWindow.ts` と `banto-tauri-panel` の `open` の `fragment`）。PR #1132 のレビューを受けて「開いた窓にだけ渡す・既定は無効・乗り換えない」に改めた（§3.3・§4.3）。admin-template は配線しない（§6）。実機の Tauri（WebView2・WKWebView・webkit2gtk）での確認は未実施（§7）。**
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

パネルの窓が「セッションをください」と頼み、**その窓を開いたメインの窓**がトークンを返す（§3.3）。パネルの窓は
`storage: 'memory'` の provider で持つ。メインのログアウト・トークンの差し替え・失効も同じ経路で知らせる。

- サーバーに手を入れない。下流のサーバー（Hub のローカルのサービス）も変えなくてよい。plugin は、`open` に
  URL の fragment を 1 つ受ける引数を足すだけ（§3.3。サーバーと交換する印ではない）。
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

### 3.3 レビューで改めたこと: 開いた窓にだけ渡す（PR #1132）

最初の形は「頼まれたら、ログイン中のメインの窓ならどれでも答える。パネルは最初に答えた窓に従い、その窓が
セッションを失ったら、次に答えた窓に従う」だった。これには穴があった:

- 同じブラウザに別のアカウントでログインしたタブがあると、パネルは**開いた元ではなく、先に答えたタブ**の
  セッションで表示される。
- 開いた元がログアウトしても、次の確認（heartbeat）で**別のログイン済みのタブへ乗り換える**。
- 配線したアプリでは、普通のブラウザのタブがすべて応答側になる（手で開いた `/panel/{id}` にも答える）。

直した形:

1. **既定は無効**。`sharePanelSession` を呼んだだけでは何も答えない。その文書が `admit(panelId)` した
   パネルにだけ答える。`createPanelPopOut` に `session` を渡すと、pop-out のたびに `admit` する。
2. **開いた元との結びつけ（切符）**。`admit` は、そのパネルの窓のための**切符**（128 bit の乱数。
   `crypto.getRandomValues`。無い環境では出さない）を出す。`createPanelPopOut` はそれを plugin の `open` の
   `fragment`（`panel-session=<切符>`）で渡し、plugin は窓の URL の fragment に載せる。パネルの窓は
   `location.hash` から切符を読み、頼むときに見せる。メインの窓は、**自分が出した（パネルの id、切符）の組**に
   だけ答え、答えにも切符を載せる。パネルは**自分の切符が載った答えだけ**を受け取る。
3. **乗り換えない**。パネルが受け取るのは、切符を持つ文書（= 開いた元）の答えだけ。開いた元がログアウトした・
   閉じた・黙った、のどれでも「ログインが必要」になり、ほかのタブ・窓が何を放送しても受け取らない。

切符について決めたこと:

- **切符は認証情報ではない**。サーバーは切符を知らない。切符でできるのは「それを出した文書に答えさせる」
  ことだけ。同じ origin の悪意のあるスクリプトは、切符もトークンも経路から読める（§4.1 の前提は変わらない）。
  切符が防ぐのは、**アプリ自身の文書の間の取り違え**（別のアカウントのタブ・別のメインの窓）。
- **運ぶ経路は URL の fragment**。fragment はサーバーへ送られない（アクセスログ・`Referer` に出ない）。
  plugin の `open` には、今まで窓ごとの値を運ぶ引数が無かった（`id`・`title`・`background` だけ。`route` と
  `url` hook はアプリ単位）ので、`fragment: Option<String>` を足した。plugin は文字の種類
  （英数字・`-`・`_`・`.`・`=`、128 字まで）だけを確かめ、作る窓の URL の fragment に載せる（意味は知らない）。
  すでに開いている窓は、`background` と同じく、そのまま。古い plugin は知らない引数を無視するので、窓は
  切符なしで開き、「ログインが必要」になる（漏れる方向には倒れない）。
- **切符の寿命は、窓が開いている間**。パネルがドックへ戻る（窓が閉じた知らせ・`closeWindows`・開けなかった）と
  `revoke` で捨て、次の pop-out は新しい切符になる。開いたままの窓を前に出す（`focus`）ときは、同じ切符を返す
  （開いている窓の URL は変わらないので、切符を替えると窓がセッションを失う）。
- **メインの窓の再読み込み**。切符はメインの文書のメモリにあるので、再読み込みで消える。`ticketStorage` を
  渡すと、切符（パネルの id → 切符）をそこへ控え、再読み込み後の文書が同じ切符に答える。置き場所は**メインの窓の
  `sessionStorage`**（その窓だけが読め、窓と一緒に消える。メインの窓のトークン自身がそこにある）。`localStorage`
  には置かない（同じ origin のすべての文書が切符を持ち、応答側になってしまう）。渡さないと、再読み込み後は
  開いていたパネルの窓が「ログインが必要」のままになる（閉じて開き直す）。**パネルの窓の側は、今までどおり
  何も永続させない**（トークンも切符も。切符は URL にあるので、パネルの窓の再読み込みでは読み直せる）。
- **開いた元がログインし直したら、パネルはその新しいセッションを受け取る**（別の利用者でも）。パネルは
  「その窓の付属」で、利用者が見ているメインの窓と同じアカウントで表示するのが意図に合う。受け取らない形
  （一度失ったら窓を開き直すまで戻らない）だと、ログインの期限切れのたびにパネルを全部開き直すことになる。
  代わりに、**セッションが替わったらパネルが持っていたデータを捨てる**ことを画面の側の要件にした（§6、
  `SessionController` の `generation`）。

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
| 既定は無効 | トークンを送るコードは `sharePanelSession` だけで、それも `admit` したパネルにしか答えない。`sharePanelSession` を呼ばない文書・パネルを 1 つも開いていない文書は何も送らない。切符を持たない窓（手で開いた `/panel/{id}`）の provider は、経路を開かず、誰にも頼まず、常に `none`。admin-template は配線しない（§6）。 |
| 答えるのは、そのパネルを開いた窓だけ | メインの窓は、頼みの（パネルの id、切符）が自分の出した組と一致するときだけ答える。id だけ・切符だけが合っても答えない。別の窓が出した切符・古い切符（`revoke` 済み）・切符の無い頼みには黙る。 |
| パネルが受け取るのは、開いた窓の答えだけ。乗り換えない | パネルの provider は、自分の切符が載った `session` だけを受け取る。ほかのログイン済みのタブ・窓の放送は、開いた元がログイン中でも・ログアウトした後でも・消えた後でも、常に捨てる。開いた元を失ったパネルは「ログインが必要」になり、**その窓**がセッションを持ち直すまで戻らない。 |
| パネルの窓同士は答えない | パネルの provider（`createPanelSessionAuthProvider`）は `request` しか送らない（`session` を送るコードを持たない）。アプリは `sharePanelSession` をメインの窓でだけ呼ぶ。 |
| メッセージの形の検証 | `parsePanelSessionMessage`。印（`banto: 'panel-session'`）・版（`v: 1`）・種類（`request` / `session`）・切符（英数字・`-`・`_` の 16〜64 字）・パネルの id（plugin と同じ: 英数字・`-`・`_` の 1〜64 字）・トークン（`null` か、1〜4096 字の文字列）を確かめ、外れたものは捨てる。余分な項目は読まない。URL の fragment の切符（`panelSessionTicketFromFragment`）も同じ形だけを通す。 |
| 応答待ちの timeout と「ログインが必要」への落ち方 | パネルの provider は作られたときに頼み、`resolve()` は最初の応答を **最長 `requestTimeoutMs`（既定 1.5 秒）** 待つ。開いた元は、トークンが無ければ `null` で答えるので、待たずに `none`。応答が無ければトークン無し = `none`（サーバーへは問い合わせない）。画面は「ログインが必要です。メインウィンドウでログインしてください」。`BroadcastChannel` が無い環境・切符の無い窓では待たずに `none`。 |
| 受け取ったトークンを鵜呑みにしない | パネルの窓は、受け取ったトークンを自分の `GET /api/auth/identity` で確かめる（`createHttpAuthProvider` の `resolve()` そのまま）。`401` なら捨てる。権限を決めるのは常にサーバー。 |
| メインがログアウトしたら、パネルは確実にセッションを失う | メインの provider の `onCredentialChanged` で、開いたパネルへ `token: null` を知らせる。パネルはトークンを捨て、`onCredentialChanged` → `SessionController` が `none` を確定する。サーバー側でもトークンは失効している（`POST /api/auth/logout`）ので、知らせが届かなくても次の要求は `401`。 |
| メインが閉じたら、パネルは確実にセッションを失う | (1) メインの `pagehide` で `token: null` を知らせる。(2) 知らせが出せなかったとき（クラッシュなど）のために、パネルは `heartbeatMs`（既定 5 秒）ごとに頼み直し、開いた元から `livenessTimeoutMs`（既定 15 秒）何も聞こえなければトークンを捨てる。(3) Tauri では、メインの窓を閉じると plugin がパネルの窓も閉じる（ADR-0037）。 |
| 失効（期限切れ・取り消し）の追従 | メインの `resolve()` が `401` でトークンを捨てたことは `onCredentialChanged` に出ない（§2 (c)）ので、`sharePanelSession` に `sessionController` を渡すと、controller の確定のたびに持っているトークンを見直して知らせる。渡さなくても、次の heartbeat の応答（`null`）で伝わる。パネル自身の要求が `401` になれば、パネルの controller が自分で `none` にする。 |
| トークンの差し替えの追従 | メインのトークンが変わるたびに、開いたパネルへ新しいトークンを知らせる。パネルは持っているトークンを差し替え、`onCredentialChanged` → controller が保留（hold）して確かめ直す。問い合わせの途中で差し替わった答えは stale として捨てる（既存の仕組み）。 |
| セッションが替わったら、前のセッションのデータを見せない | 開いた元が別の利用者でログインし直すと、パネルの controller の `generation` が変わる。パネルの画面は、データを `generation` ごとに作り、違う `generation` のデータは描かない（§6。admin-template の `routes/panel/[id]/sessionData.ts`）。 |
| パネルの窓に認証情報を永続させない | トークンは provider の変数だけ（`storage: 'memory'`）。`localStorage`・`sessionStorage` は読まず、書かない（試験で確かめる）。再読み込みで消え、開いた元にもう一度頼む。切符も保存しない（URL の fragment から読み直す）。メインの窓の `ticketStorage`（任意）が控えるのは切符だけで、トークンは今までどおりメインの provider の置き場所にしかない。 |
| パネルの窓はセッションを作らない・終わらせない | パネルの provider の `login`・`enterGrant`・`changePassword` は断る（サーバーへ送らない）。`logout` は自分の写しを捨てるだけ（サーバーへ送らないので、メインのセッションは残る）。 |

### 4.3 従うのは、開いた窓 1 つ。乗り換えない

同じ origin には、ログイン中の文書が複数あり得る（ブラウザの別のタブ、別のメインの窓。別々の利用者のことも
ある）。パネルが従うのは**自分を開いた文書 1 つ**（切符で決まる）で、これは窓の一生変わらない。

- 開いた元がログアウトした・閉じた（`pagehide`）・黙った（`livenessTimeoutMs`）とき、パネルは
  「ログインが必要」になる。ほかの文書のセッションへは**自動では乗り換えない**（切符が違う答えは読まない）。
- パネルは同じ切符で頼み続ける。開いた元がログインし直せば（`ticketStorage` があれば、再読み込みの後でも）、
  その新しいセッションを受け取る。別の利用者でも受け取る（§3.3 の理由）。このときパネルの controller の
  `generation` が変わるので、画面はデータを作り直す。
- 同じ id のパネルを、2 つのメインの窓がそれぞれ自分の窓に開いていても、切符が違うので混ざらない。

### 4.4 自分で手放したトークンは、同じ知らせからは取り直さない

パネルが自分で捨てたトークン（サーバーが `401` を返した、`logout()` を呼んだ）は、メインが同じトークンを
知らせ直しても取り直さない（メインがまだ気づいていない失効を、heartbeat のたびに確かめ直す繰り返しを避ける）。
別のトークンか、メインが一度 `null` を知らせた後の同じトークンは受け取る。

## 5. 口（`@banto/admin-core` と `banto-tauri-panel`）

```ts
// メインの窓
const share = sharePanelSession({
	authProvider, // createHttpAuthProvider(...)。getToken と onCredentialChanged だけ使う
	sessionController: getSessionController(), // 任意。失効をすぐ知らせる
	ticketStorage, // 任意。切符をメインの窓の再読み込みの先へ控える（sessionStorage）
	channelName, // 任意。既定 'banto.auth.panel-session'
	createChannel // 任意。既定は BroadcastChannel（試験・独自の経路の差し替え）
});
// share.admit(panelId) -> 切符 / share.revoke(panelId) / share.stop()

const popOut = createPanelPopOut({ /* ... */ session: share }); // pop-out のたびに admit、戻ったら revoke

// パネルの窓
const authProvider = createPanelSessionAuthProvider({
	panelId, // ルートの {id}
	ticket: panelSessionTicketFromFragment(location.hash), // null なら誰にも頼まない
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
  - `{ banto: 'panel-session', v: 1, type: 'request', panel, ticket }` — パネル → 開いた窓。
  - `{ banto: 'panel-session', v: 1, type: 'session', ticket, token }` — 開いた窓 → そのパネル。`token: null` は
    「セッションが無い」。
- `panelWindow.ts`: `openPanelWindow` の options に `fragment?: (id) => string | undefined`（plugin の `open` の
  `fragment` へ）。`createPanelPopOut` の `session?: { admit, revoke }` は、窓を頼むたびに `admit` して
  `panel-session=<切符>` を fragment にし、パネルがドックへ戻るときに `revoke` する。
  切符を作れない（`admit` が `undefined`）ときは `open` を呼ばず、`open` の失敗と同じ経路（`onError`・パネルはドックに残る）に乗せる。
- `banto-tauri-panel`: `open` に `fragment: Option<String>`（`validate_fragment`: 英数字・`-`・`_`・`.`・`=`、
  1〜128 字）。作る窓の URL の fragment に載せる（`url` hook が返した URL に fragment があれば置き換える。
  `on_window_created` があるときは、navigate する先に載せる）。ほかの挙動は変わらない。
- パネルの provider の `resolve()` は、最初の応答（か timeout）を待ってから、持っているトークンを確かめる。
  待っている間にトークンが届いたら `StaleAnswerError`（controller が聞き直す。既存の「問い合わせの途中で資格情報が
  変わった」と同じ扱い）。
- Tauri の provider には対の口が無い（IPC のある窓は、プロセスの session slot を共有するので要らない）。

## 6. admin-template は配線しない

最初の形は、`lib/banto/setup.ts` の `server` の枝で「パネル以外のすべての文書が応答側、トークンの無い
`/panel/{id}` の文書が受け取る側」と配線していた。レビューを受けて**外した**。理由:

- テンプレートには、この経路を使う場面が無い。
  - Tauri 版のパネルの窓は IPC でセッションを共有する（§2 (a)）。
  - `server` の枝は `isTauri()` が偽のときだけ通る = ブラウザ。ブラウザには pop-out が無い
    （`createPanelPopOut(...).onPopOut` は `undefined`）ので、切符を出す場面が無い。
- 使う場面が無い配線は、普通のブラウザのタブを応答側にするだけで、危険の側にしか働かない。
- この経路が要るのは「HTTP の provider で動くデスクトップのシェル ＋ `banto-tauri-panel` の pop-out」
  （下流の Hub の形）。そのシェルは自分の composition root を持つので、そこで配線する。手順は
  [docs/recipes/panel-windows.md](../recipes/panel-windows.md) と
  [`@banto/admin-core` の README](../../packages/admin-core/README.md)。

テンプレートに残したもの:

- `routes/panel/[id]/+page.svelte`: 最初の確認の後は controller の snapshot に**従う**（今までは最初の答えを
  持ち続けていた）。Tauri の窓（IPC）には窓の間の知らせが無いので、その窓の controller がセッションを確かめ直した
  とき（要求の失敗など）に従う。Hub の形で使うときは、引き渡しの知らせにすぐ従う。
- **データはセッションの `generation` ごと**（PR #1132 のレビュー）。セッションが戻ったとき、それは別の利用者の
  ものかもしれない。データの口（`createDashboardData()` → `ListResource`）は、読み込み中・失敗の後に前の行を
  残すので、使い回すと前の利用者の行を新しいセッションの下で描く。`routes/panel/[id]/sessionData.ts` が
  `generation` ごとにデータを作り（違う `generation` を頼まれたら、前のものを dispose してから空のものを作る）、
  ページは「今の `generation` のデータ」だけを描く。ログアウト（`none`）で捨てる。確かめ直しの間（`unknown`）は
  持ち続け、同じ `generation` に戻れば使う（`routes/(app)/+layout.svelte` の世代つきの作り直しと同じ考え方）。
- 文言は既存の `dashboard.panelLoginRequired` / `dashboard.panelChecking` をそのまま使う（新しいキーは無い）。
- `lib/banto/setup.ts`・`environment.ts` は、この Issue の前と同じ（conventions §10 の 3 分岐は provider 層の中のまま）。
- scaffold: `routes/panel`（`sessionData.ts` とその試験も）は dock を外すプリセットで消える。`setup.ts` に配線が
  無いので、dock / pop-out を外したアプリに応答側が残ることは無い（minimal・display の dry-run で確かめた）。

## 7. 試験と未検証

- 単体（`packages/admin-core/tests/panelSession.test.ts`）: メッセージの検証、fragment の切符、引き渡し、
  web storage に触れないこと、timeout、後からのログイン、**既定では何も答えない**、**開いていないパネルの id には
  答えない**、**切符が合わないと答えない**、**切符の無い窓は誰にも頼まない**、`admit` / `revoke`、
  **2 つのメインの窓があっても開いた窓のセッションだけを受け取る**、**開いた窓のログアウト・`pagehide`・無応答で
  `none` になり、ほかの窓へ乗り換えない**、開いた窓のログインし直しは受け取り `generation` が変わる、
  `ticketStorage`（再読み込み）、差し替え、controller の追従、失効、`pagehide` / `pageshow`、`401` の取り直しを
  しない、パネル同士は答えない、断る操作、壊れたメッセージ、`dispose`、Node の本物の `BroadcastChannel` での往復。
- 単体（`packages/admin-core/tests/panelWindow.test.ts`）: `fragment` を `open` へ渡す、`session` があると
  pop-out で `admit` して fragment に載せる、閉じた知らせ・`closeWindows`・開けなかったときに `revoke` する、
  `focus` は同じ切符、`revoke` が投げてもパネルは戻る。
- 単体（`crates/banto-tauri-panel` の `config.rs`）: `validate_fragment`。
- admin-template（`routes/panel/[id]/sessionData.test.ts`）: `generation` が変わるとデータが作り直される
  （前のものは dispose、新しいものは空）、同じ `generation` は持ち続ける、`drop`。
- **未検証**:
  - 実機の Tauri で、メインの窓とパネルの窓（`url_on_main_origin`）の間を `BroadcastChannel` が届くこと
    （WebView2・WKWebView・webkit2gtk）。仕様上は同じ origin・同じプロファイルで届くが、この開発環境では
    `src-tauri` を動かせない。届かない環境では、パネルは timeout の後「ログインが必要」になる（今までと同じ
    見え方に落ちるだけで、トークンが漏れる方向には倒れない）。
  - 実機で、`open` の `fragment` が窓の `location.hash` に届くこと（`plugin.rs` はコンパイルと clippy まで。
    `WebviewUrl::External` は `Url::set_fragment`、`WebviewUrl::App` は Tauri が path を `Url::join` するので
    `#` 以降が fragment になる — tauri 2.12〜2.13 のソースで確かめた）。
  - `routes/panel/[id]/+page.svelte` の effect の配線そのもの（コンポーネントの試験は無い。規則は
    `sessionData.ts` の単体と型検査まで）。
  - Hub の側（tyaro/banto-industrial#1399）で実機を確かめる。
