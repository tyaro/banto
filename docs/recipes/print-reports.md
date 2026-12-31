# 1 件の単票と一覧を印刷する

アプリ作者向け。`@banto/report` で、見積（`quotes`、明細つき）の「1 件の単票」と「一覧」を印刷する手順（#1367）。
ここに載せるコードは製品に入っていない。自分のアプリに書き足す。

パスは `apps/admin-template/` が起点。`lib/` は `src/lib/`。
手本は商品の日報（`src/routes/(app)/items/report/+page.svelte` と `lib/banto/reports/daily.md`）。
テンプレートの構文は[帳票の設計 §3.1〜§3.2](../design/report-plan.md)、部品は [`@banto/report`](../../packages/report/README.md)。

**帳票を外したコピーでは使えない。** `scaffold` の `minimal`・`standard`・`display` は帳票を外す
（[外せる資産](remove-optional-assets.md)）。見本の見積を外したコピーでは、自分のリソースに読み替える。

## 何ができるか

| 紙   | 開く場所                                   | 出すもの                                     |
| ---- | ------------------------------------------ | -------------------------------------------- |
| 単票 | 詳細画面（`/quotes/<id>`）の「印刷」       | 件名・得意先・発行日・明細の表・合計         |
| 一覧 | 一覧の「…」（その他の操作）→「一覧を印刷」 | 定義したビューの条件と並びで、全件の表と合計 |

どちらもプレビューの画面を開き、そこの「印刷」でブラウザーの印刷の画面を出す。PDF はその画面で保存する。

足すファイル。

| ファイル                                          | 中身                       |
| ------------------------------------------------- | -------------------------- |
| `lib/banto/reports/quote.md`・`quoteList.md`      | テンプレート               |
| `lib/banto/reports/quoteData.ts`                  | 帳票に渡すデータを作る関数 |
| `src/routes/(app)/quotes/[id]/print/+page.svelte` | 単票の画面                 |
| `src/routes/(app)/quotes/print/+page.svelte`      | 一覧の印刷の画面           |

ルートを足すだけで、ナビは「見積」が選ばれたままになり、ヘッダーの題名も「見積」になる。`navigation.ts` への登録は要らない。

## 単票

### テンプレート

```markdown
# 御見積書

**{{ title }}**

得意先: {{ customer }}

発行日: {{ issuedOn | date }}

{{#if lines}}
| 品名 | 数量 | 単価 | 金額 |
| ---- | ---: | ---: | ---: |
{{#each lines}}
| {{ description }} | {{ quantity | number }} | {{ unitPrice | yen }} | {{ amount | yen }} |
{{/each}}
{{/if}}

{{#if noLines}}
明細はありません。
{{/if}}

**合計: {{ total | yen }}**

見積番号 {{ id }} / 作成日時 {{ createdAt }}
```

- `else` は無い。0 行の表示は、別の真偽値（`noLines`）で書く。
- 表の行を繰り返すときは、`{{#each}}` の次の行を `|` で始める。
- `{{#each}}` の中のパスは、その行の要素だけを指す。外の値は参照できない。
- 英語の画面向けは `quote.en.md` を別に作り、日報と同じく `getLocale()` で選ぶ。
- テンプレートは `lib/banto/reports/` に置く。ルートの `.prettierignore` がここの `.md` を整形から外している。
  ほかの場所に置くと、整形で繰り返しの行が壊れることがある。

### データ

計算はテンプレートに書けないので、関数で作る。紙に出すキーだけを写す。

```ts
import { lineAmount, type LineValue } from '#lib/banto/quotes/quoteLines.js';

export interface Quote {
	id: number;
	title: string;
	customer: string | null;
	issuedOn: string | null;
	total: number;
	lines?: LineValue[];
}

/** `| date` や `| yen` は `null` を "null" と出すので、空欄はここで文字にする。 */
const orDash = (value: string | null): string => value || '—';

export function quoteData(quote: Quote, createdAt: string) {
	const lines = (quote.lines ?? []).map((line) => ({
		description: line.description,
		quantity: line.quantity,
		unitPrice: line.unitPrice,
		amount: lineAmount(line)
	}));
	return {
		id: quote.id,
		title: quote.title,
		customer: orDash(quote.customer),
		issuedOn: orDash(quote.issuedOn),
		total: quote.total,
		lines,
		noLines: lines.length === 0,
		createdAt
	};
}
```

`createdAt` は、同じファイルに置く `timestamp()`（端末の時刻を `YYYY-MM-DD HH:mm` にする数行の関数）で、
**読んだ時に 1 回**作る。

### 画面

値 1 つの読み込みは `ValueRead`（`lib/resource/valueRead.svelte.ts`）に任せる。

```ts
// src/routes/(app)/quotes/[id]/print/+page.svelte（import は省略）
const template = getLocale() === 'ja' ? templateJa : templateEn;
// 一度だけ読む: (app) のレイアウトがルートの引数でページを作り直す。
const id = page.params.id ?? '';

const read = new ValueRead(async () => {
	const scope = currentSessionScope();
	const quote = await getDataProvider().getOne<Quote>('quotes', Number(id));
	// 読んでいる間にセッションが替わったら、前の人の返事は使わない。
	return isCurrentSessionScope(scope) ? { quote, createdAt: timestamp() } : null;
});

$effect(() => {
	// 変わったと分かった紙は消してから読み直す。
	const stopFollowing = onInvalidate('quotes', () => void read.renew());
	untrack(() => void read.load());
	return stopFollowing;
});
```

表示は日報と同じ 3 つに分ける。

- `read.error`: `PageHeader hideTitle` と `ResourceLoadFailure`。帳票は出さない。
- `read.value`: `ReportView`。`data={quoteData(read.value.quote, read.value.createdAt)}`、`locale={formatLocale()}`、
  `title` と、`messages`（印刷ボタンと警告の文言）を渡す。
- それ以外: `LoadingState`。

`ReportView` の外に置く「戻る」のリンクは、`@media print` で隠す。
ヘッダーとサイドバーは、`ReportView` がある間だけ `app.css` が隠す。

### ボタン

詳細画面（`src/routes/(app)/quotes/[id]/+page.svelte`）の `ResourceDetail` に `actions` を渡す。
`goto`・`resolve`・`m` の import を足す。

```svelte
<ResourceDetail resource={quotesResource} {id}>
	{#snippet actions()}
		<button
			type="button"
			class="banto-btn banto-btn--secondary"
			onclick={() => void goto(resolve(`quotes/${id}/print`))}
		>
			{m['quotes.print']()}
		</button>
	{/snippet}
</ResourceDetail>
```

- 紙に出るのは**保存済みの値**。未保存の変更があるまま押すと、破棄するかを聞かれる。
  破棄して進むと、保存済みの値で開く。
- ボタンが出るのは詳細のページだけ。一覧の横に開く詳細（ドロワー）には出ない。

文言は `messages/ja.json` と `en.json` に足す（`quotes.print`・`quotes.printList`・`quotes.printBack`・
`quotes.viewIssued`・`quotes.printNotMade`・`quotes.printChanged`・`quotes.printTooMany`）。

## 一覧

### 条件を 1 か所にする

印刷の条件は、定義のビュー（`list.views`）にする。一覧の「ビュー」と印刷が同じものを使う。

```ts
// lib/banto/resources/quotes.ts（ResourceListView は '#lib/resource/types.js' から import する）
export const QUOTES_PRINT_VIEW: ResourceListView = {
	id: 'issued',
	label: () => m['quotes.viewIssued'](),
	filters: [{ field: 'issuedOn', op: 'not_null', value: null }],
	sort: [{ field: 'issuedOn', direction: 'desc' }]
};

// quotesResource の定義の中
list: {
	views: [QUOTES_PRINT_VIEW],
	// columns は今のまま
},
```

**画面で今かけている絞り込み・並び・検索は、印刷に渡らない。** 一覧の `actions` は引数の無い snippet だから。
紙の条件を変えたいときは、ビューと印刷の画面を足す。

### 全件を読む

`readAllRows`（`lib/resource/exportRows.ts`）で全ページを読む。1 回の読み込みの行だけで紙を作ると、
一部の表と合計が全体に見える。件数はページを読むたびに確かめ、多すぎるときは作らない。
最初に 1 回だけ確かめると、読む間に増えた分で上限を超えることがある。

```ts
// src/routes/(app)/quotes/print/+page.svelte（import は省略）
/** 紙にする件数の上限。超えたら、切り詰めずに作らない。 */
const PRINT_ROW_LIMIT = 1000;

let latestRead = 0;
let left = false;

const read = new ValueRead(async () => {
	const ticket = ++latestRead;
	const scope = currentSessionScope();
	const provider = getDataProvider();
	const { sort, filters, search } = presetViewContent(QUOTES_PRINT_VIEW);
	const conditions = { sort, filters, ...(search ? { search } : {}) };
	const isCurrent = () => !left && ticket === latestRead && isCurrentSessionScope(scope);
	// ページごとに件数を見て、上限を超えたらそこで読むのをやめる。
	let totalCount = 0;
	const result = await readAllRows<Quote>(
		async (params) => {
			const page = await provider.getList<Quote>('quotes', params);
			totalCount = page.totalCount;
			return page;
		},
		conditions,
		{ pageSize: PRINT_ROW_LIMIT, isActive: () => isCurrent() && totalCount <= PRINT_ROW_LIMIT }
	);
	if (isCurrent() && totalCount > PRINT_ROW_LIMIT) {
		return { kind: 'tooMany' as const, totalCount };
	}
	return result.kind === 'ok' ? { ...result, createdAt: timestamp() } : result;
});

$effect(() => {
	const stopFollowing = onInvalidate('quotes', () => void read.renew());
	untrack(() => void read.load());
	return () => {
		left = true;
		stopFollowing();
	};
});
```

`ReportView` を出すのは `read.value?.kind === 'ok'` のときだけ。

- `'tooMany'`: 件数と上限を出す。切り詰めた紙は作らない。
- `'changed'`（読む間の変化を検出した）: 作らずに、再読み込みを出す。
- `read.error`: `ResourceLoadFailure`。

上限の 1,000 は目安。自分の紙の量で決める。試しの 1,000 行は、A4 横で 51 ページになった。
行が多いほど、読む量と画面の重さが増える。

### テンプレートとメニュー

`quoteList.md` は、条件・作成日時・件数を表の上に置く。

```markdown
# 見積一覧

条件: {{ condition }} / 作成日時 {{ createdAt }} / {{ count | number }}件

{{#if rows}}
| 番号 | 件名 | 得意先 | 発行日 | 合計 |
| ---: | ---- | ------ | ------ | ---: |
{{#each rows}}
| {{ id }} | {{ title }} | {{ customer }} | {{ issuedOn | date }} | {{ total | yen }} |
{{/each}}
{{/if}}

{{#if empty}}
該当する見積はありません。
{{/if}}

**合計: {{ sum }}**
```

`condition` には `QUOTES_PRINT_VIEW.label()` を渡す。`count`・`sum`・`empty`・`rows` は `quoteData.ts` で作る。
`rows` の空欄は、単票と同じく `orDash` を通す。

**一覧の合計は `BigInt` で足す。** 見積 1 件の合計は `number` で正確に表せるが、多くの見積を足すと、
正確に表せる整数の範囲（約 9,007 兆）を超えることがある。`yen` は `BigInt` を書式化しないので、文字にしてから渡す。

```ts
/** 合計を正確に足して、通貨の文字にする。`number` で足すと、大きな合計で 1 円がずれる。 */
export function sumYen(quotes: Quote[], locale: string): string {
	const sum = quotes.reduce((total, quote) => total + BigInt(quote.total), 0n);
	return `¥${sum.toLocaleString(locale)}`;
}
```

`sum` には `sumYen(quotes, formatLocale())` を渡す。テンプレートでは `{{ sum }}` とだけ書く。

件名などが長いと、番号や日付の列が折り返す。一覧は `ReportView` に `orientation="landscape"`（A4 横）を渡した。

メニューは `src/routes/(app)/quotes/+page.svelte` に足す。`goto`・`resolve`・`Printer`・`MenuItem`・`m` の import を足す。

```svelte
<ResourceListPage resource={quotesResource}>
	{#snippet actions()}
		<MenuItem
			label={m['quotes.printList']()}
			icon={Printer}
			onSelect={() => goto(resolve(`quotes/print`))}
		/>
	{/snippet}
</ResourceListPage>
```

## 守ること

- **条件と作成日時を紙に入れる。** 印刷した紙は更新されない。全件か、いつの値かが紙で分かるようにする。
- **古い値を印刷できる状態で残さない。** 変更の通知（ほかの端末の保存も）で帳票を消して読み直す。
  失敗したときと、読む間の変化を検出したときは、帳票を出さない。
- **一覧は、ある一瞬の値とは限らない。** ページに分けて読むので、読み終えた行がその後に変わったことや、
  同じ件数の入れ替わりは、`readAllRows` では分からないことがある。作成日時は、読み終えた時刻である。
  一瞬の値の保証が要る帳票（締めの集計など）は、確定したデータか、サーバー側の 1 回の読み取りから作る。
- **読める人だけが印刷できる。** 読むのは普段の `getOne` / `getList` で、サーバーの読み取りの権限がそのまま効く。
  ボタンを隠しても権限にはならない。印刷のための口を足すときは、[不変条件](../conventions.md)に従う。
- **見せたくない欄は、データに入れない。** 読ませたくない値は、サーバーから返さない。
- 値は常に文字として出る。`|`・改行・`<script>`・`**`・`{{ }}` を含む値でも、表は崩れず、HTML にもならない。
  改行は空白になる。

## 印刷と PDF

確かめたのは、ヘッドレスの Chromium で `banto-serve` の画面を開いて作った PDF。

- サイドバー・ヘッダー・ボタンは出ない。メニューバーの形でも出ない。
- **ドックの形では、ドックが紙に出る。** 印刷する人はサイドバーかメニューバーの形にするか、
  アプリ側の印刷用の CSS で隠す。
- 複数ページの表は、見出しの行が各ページに出て、行は途中で切れない。
- 余白は、紙の 12mm に帳票の内側の 12mm が足されて、端から約 24mm になる。

確かめていないもの: ブラウザーの印刷の画面からの操作、実際のプリンター、Chromium 以外のブラウザー、
デスクトップ版（Tauri）、スマートフォン。

## できないこと

- 一覧の画面で今かけている絞り込みを、そのまま印刷する。
- サーバー側で PDF を作る、まとめて配る、自動で印刷する。
- テンプレートの中で計算する、`else` を書く、繰り返しの中から外の値を使う。
