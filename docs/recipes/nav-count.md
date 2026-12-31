# ナビの項目に件数を出す

アプリ作者向け。「期限切れ 3 件」「承認待ち 2 件」のような、対応が要る数をナビの項目に出す手順（#1366）。
作りの理由は[設計メモ](../design/nav-count-design.md)にある。

ファイルはどれも `apps/admin-template/src/lib/` の下。

## 何ができるか

項目に件数を登録すると、次の場所に丸いバッジが出る。

| 場所                     | 見え方                               | 件数を押すと                                           |
| ------------------------ | ------------------------------------ | ------------------------------------------------------ |
| サイドバー               | 件数の丸                             | 絞った一覧が開く（件数のリンクは、項目のリンクとは別） |
| サイドバー（折りたたみ） | 点                                   | 押せない（項目を押すと、素の一覧）                     |
| ドック・メニューバー     | 件数の丸（グループと「その他」は点） | 押せない（項目を押すと、素の一覧）                     |

- 900px 以下でサイドバーを重ねて出すときは、サイドバーと同じ。
- 0 件と、まだ取れていない間は何も出さない。100 件以上は `99+`。
  正確な数は、読み上げにはどのナビでも出る。**マウスで見られる（ツールチップ）のはサイドバーだけ**で、ドックとメニューバーには出ない。
- コマンドパレットには出さない。
- バッジは 1 項目に 1 つ。件数を登録した項目では、未確認の変更のバッジ（`nav.badge` / `badgeResource`）は出ない。

見本の項目には、件数を登録していない。

## 一覧の条件で数える（点検の期限切れ）

リソースの項目は、定義のビュー（`list.views`）の ID を `nav.count` に書くだけでよい。
数えるのも、押して開くのも、そのビューの条件になる。

```ts
// banto/resources/inspections.ts（条件と件数に関わる所だけ。schema・capabilities などは省略）
import { ClipboardCheck } from '@lucide/svelte';
import type { FilterState } from '@banto/grid-svelte';
import { todayDate } from '@banto/ui';
import * as m from '#lib/paraglide/messages.js';
import { defineResource } from '#lib/resource/types.js';

const OVERDUE_VIEW_ID = 'overdue';

/** 期限切れ = 期限が今日より前で、まだ済んでいない。 */
const overdueFilters = (): FilterState[] => [
	{ field: 'dueOn', op: 'lt', value: todayDate() },
	{ field: 'doneOn', op: 'is_null', value: null }
];

export const inspectionsResource = defineResource({
	name: 'inspections',
	path: '/inspections',
	// label・schema・capabilities などは省略
	list: {
		views: [
			{
				id: OVERDUE_VIEW_ID,
				label: () => m['inspections.viewOverdue'](),
				// getter にする。数えるたび・開くたびに「今日」を作り直す。
				get filters() {
					return overdueFilters();
				},
				sort: [{ field: 'dueOn', direction: 'asc' }]
			}
		]
	},
	nav: {
		icon: ClipboardCheck,
		count: {
			view: OVERDUE_VIEW_ID,
			// 読み上げと、サイドバーのツールチップの文（「期限切れ 3 件」）。必須。
			label: (count) => m['inspections.navOverdue']({ count })
		}
	}
});
```

- 文言のキー（`inspections.viewOverdue`・`inspections.navOverdue`）は、自分で `messages/` に足す。
- この例は、`dueOn`・`doneOn` が `YYYY-MM-DD` の日付で、済んでいない行の `doneOn` が NULL である前提。
- 日付は `filters` の getter の中で作る。定数にすると、画面を開いたままの日付の変わり目で古い日付を使い続ける。
- 数えるのは、ビューの `filters` と `search` に当たる行。`getList` を `limit: 0` で呼び、`totalCount` を読む。サーバーの口は足さない。

件数を押すと `/inspections?view=overdue&view.strict=server` が開く。一覧はその表示の間だけサーバー側の読み込みになり、
条件を全部当てる。利用者が保存した読み込み方は変わらない。当てられない条件があるときは、何も当てずに「適用できません」と知らせる。
取った時点の後にデータや日付が変わると、次に取り直すまで、数と一覧の件数はずれる。

`nav.count` が使えるのは、次を全部満たすとき。

- `view` が `list.views` にある。
- そのビューに `'required'` の引数が無い。
- `list.loadModes` に `server` がある（省略したときは `server` だけ）。
- ビューの条件と並びの列が、すべてサーバー側の一覧にある（`id` と、スキーマの欄のうち `password`・`file` でないもの）。

満たさないと `defineResource` が例外を投げる。`defineResource` を通さない定義では、開発ビルドの console に理由が出て、件数は出ない。

取り直す間隔は `count.intervalMs` で変えられる（省くと 5 分。1 分より短くはならない）。

## 条件で書けないときは、関数で書く

リソースでない項目や、一覧の条件で数えられないものは、`navigation.ts` の手書きの項目（`allNavItems`）に `count` を書く。
`read` は 0 以上の整数を返す関数なら何でもよい。

```ts
// navigation.ts の allNavItems に足す（ClipboardList は @lucide/svelte から import する）。
// countMyApprovals: () => Promise<number> は自分で書く。
{
	path: '/approvals',
	label: () => m['approvals.nav'](),
	icon: ClipboardList,
	count: {
		read: countMyApprovals,
		label: (count) => m['approvals.navWaiting']({ count }),
		resources: ['approvals'], // このリソースの変更の通知で取り直す。省くと間隔だけ
		href: () => resolveAppPath('/approvals'), // 省くと押せない
		intervalMs: 10 * 60_000 // 省くと 5 分
	}
}
```

- `/approvals` のルートは先に作る（`path` はあるルートだけが型を通る）。
- `href` の先の一覧と件数を合わせるのは、作者の役目。
- `read` が `ProviderError` の `forbidden` / `unauthorized` で失敗すると、数を消す。ほかの失敗では前の数が残る。
  自前の通信を書くときは、権限の失敗をこの形で投げる。
- `read` の中で「今日」などを使うときは、呼ばれるたびに作る。
- サーバーの口を足すときは、[不変条件](../conventions.md)に従う（REST と Tauri の両方で、同じ認可と監査）。

## いつ取るか・取らないか

取るのは `(app)` の画面にいる間だけ。ナビの形を切り替えても取り直さない。

| きっかけ                                         | 動き                                                                                             |
| ------------------------------------------------ | ------------------------------------------------------------------------------------------------ |
| 画面を開いた・項目が新しく見えた                 | 1 つずつ順に取る                                                                                 |
| `resources` の変更の通知（自分の保存も）・再接続 | 最初の通知から 1 秒後に 1 回                                                                     |
| 前の取得から、間隔（既定 5 分）が過ぎた          | 前の取得の後にキー・ポインターの押下・タブへ戻る操作があれば取る。無ければ、次の操作のときに取る |

- タブが隠れている間は送らない。要ると分かった分は、見えたときに 1 回取る。
- 操作を条件にするのは、タイマーだけでログインを保ち続けないため。ただし、変更の通知からの取得は、
  見えているタブなら操作が無くても送る。その要求はセッションの無操作の期限を延ばす。
- 失敗しても知らせない。前の数が残り（権限が無いという失敗では消える）、次のきっかけで取り直す。1 回の取得は 30 秒で見切る。
- 数はどこにも保存しない。開くたびに取り直す。

### セッションが変わったとき

ログアウトや人の入れ替わりで、数はすぐ全部消える。その後は、新しい項目の一覧を `navCounts.start` に渡されるまで取らない。

標準のシェル（`routes/(app)/+layout.svelte`）は配線済み。**シェルを自作している人は、セッションが変わるたびに、
一覧が同じでも `start` を呼び直す。**

```ts
const countEntries = $derived(
	navCountEntries(navSections({ publicViewer: sessionStore.publicViewer, role: sessionStore.role }))
);
$effect(() => {
	void sessionController.snapshot; // セッションの変化でも走らせる
	navCounts.start(countEntries);
});
$effect(() => () => navCounts.stop());
```

## 負荷

件数 1 つ・タブ 1 つにつき、操作している間は 5 分に 1 回と、関係するリソースの変更のたびに 1 回、`COUNT(*)` が走る。

- **数える条件の列には索引を付ける。** 無いと、毎回表を全部読むことがある。
- **登録は数個までにする。** 数の上限は無いが、登録の数だけ要求が増える。

## 返事の返らない `read`

30 秒で返らない `read` が残っている項目は、変更の通知では取らず、間隔ごとにだけ取る。

返事の返らない `read` が 3 つ溜まると、その項目は取り直されない。どれかが返るか、画面を再読み込みするまで続く。
セッションが替わっても、この上限は解けない。同じセッションの間は古い数が残り、セッションが変わると消える。
自分で通信を書くときは、必ず終わるように時間切れを付ける。

## 表示は認可ではない

項目や件数を出す・出さないは、画面の見た目だけ（`adminOnly`・`publicViewer` も同じ）。
データを読める人は、サーバーの権限で守る。

## やらないこと

次は、この仕組みに入っていない（[設計メモ §12](../design/nav-count-design.md#12-入れないもの)）。

- 永続する通知・既読の管理・ベルの履歴。OS の通知、音、タブの題名やアイコンへの数の表示。
- サーバーが決まった時刻に数えること、サーバーから数を配ること、日付が変わる瞬間に合わせた取り直し。
- 件数の専用の口、集計の表、キャッシュ、複数のタブの間での数の共有。
- 数の色分け、1 つの項目に複数の数を出すこと、コマンドパレットへの表示。
- ドックとメニューバーで件数を押せるようにすること。
- 生成器（`pnpm banto add resource`）での指定。
