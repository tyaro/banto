# @banto/ui

Banto の汎用 UI 部品（Svelte 5）。管理画面のページ見出し・カード・状態表示など、
アプリのコードに依存しない小さな部品を共有する（Issue #220、
[ADR-0018](../../docs/adr/0018-shared-ui-package.md)）。文言・アイコン・状態・操作は
props / snippet / コールバックで受け取り、アプリのストア・`$app/*`・Tauri・他の `@banto/*`・
サードパーティのパッケージは import しない（`verify:architecture` の rule
`package-bare-imports` が `svelte`・`svelte/*`・相対パス以外を落とす）。

段階 1 の部品は次の 7 つ。段階 2a でメニュー部品（4 つ、下の表の後）、段階 2b で
`CommandPalette`（その後）、段階 2c でトースト（`createToastStore()` + `ToastHost`、その後の節）を足した
（段階 2 は完了。ADR-0018 §8）。段階 4 で `Modal`・`Drawer` と Esc・フォーカスの層の補助を足した
（トーストの後の節。ADR-0018 §10）。段階 5 でドック風のランチャー `LauncherBar` を足した
（層の補助の後の節。ADR-0018 §11）。段階 6 でヘッダーの行に入れるナビ `HeaderNav` を足した
（`LauncherBar` の後の節。ADR-0018 §12）。

| 部品                  | 役割                                                                                                                                                                   | props / snippet                                                                                                                                                                               |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `PageHeader`          | ページの `<h1>` + 説明 + 操作（`view-transition-name`）                                                                                                                | `title` `hideTitle?` `description?` `actions?`(snippet)                                                                                                                                       |
| `SurfaceCard`         | 区画・カードの面（`<h2>` 見出し + 本文 + フッタ）                                                                                                                      | `title?` `description?` `children` `footer?`                                                                                                                                                  |
| `StatusBadge`         | 状態/ロールのバッジ（色だけに頼らず常にアイコンを出す）                                                                                                                | `variant` `label` `icon?`                                                                                                                                                                     |
| `IconButton`          | アイコンだけのボタン（`label` が `aria-label` と `Tooltip`。`title` は付けない）                                                                                       | `label` `icon` `size?`(`'sm'`/`'md'`) `onclick`                                                                                                                                               |
| `Tooltip`             | ホバー・キーボードのフォーカスで出る短い説明（`role="tooltip"`。吹き出しに乗っても消えない、Esc で閉じる）                                                             | `text` `describe?`(既定 `true` = `aria-describedby`) `delay?` `children`(snippet。受け取った props をトリガーに展開)                                                                          |
| `Tabs`                | 同じページの中で表示を切り替えるタブ（`.banto-tabs`。ページのリンクは `.banto-section-nav`）。閉じる操作・未保存の印は[文書タブ](#文書タブtabs-の閉じる操作未保存1114) | `tabs`(`TabItem[]`) `value?`(bindable) `label?`/`labelledby?` `activation?` `onchange?` `keepMounted?` `hideSingleTab?` `confirmClose?` `onclose?` `emptyFocus?` `messages?` `panel`(snippet) |
| `SegmentedControl`    | 少しの選択肢から 1 つ（`.banto-segmented`。中身はネイティブのラジオ、外枠は `radiogroup`）                                                                             | `options`(`SegmentedOption[]`) `value?`(bindable) `name` `label?`/`labelledby?` `size?` `disabled?` `onchange?`                                                                               |
| `Pagination`          | 前・次とページの表示だけのページ送り（[Pagination](#pagination1070)。制御された部品、件数の選択と全件数は任意）                                                        | `page` `pageCount?` `hasNext?` `onPageChange` `pageSize?` `pageSizeOptions?` `onPageSizeChange?` `totalCount?` `label?` `messages?`                                                           |
| `Button`              | 文字のボタン（`@banto/theme` の `.banto-btn`。`loading` は幅を変えずスピナー）                                                                                         | `variant?` `size?` `loading?` `icon?` `type?` `disabled?` `onclick` `children`                                                                                                                |
| `EmptyState`          | ページ単位の「データなし」                                                                                                                                             | `icon?` `title` `description?` `action?`(snippet)                                                                                                                                             |
| `ErrorState`          | ページ単位のエラー（`role="alert"`）                                                                                                                                   | `icon?` `title` `description?` `action?`(snippet)                                                                                                                                             |
| `LoadingState`        | ページ単位の読み込み中（スケルトン + `aria-live` の文言）                                                                                                              | `label?` `lines?`                                                                                                                                                                             |
| `WorkspaceBackground` | ワークスペースの最背面の飾りの層（[WorkspaceBackground](#workspacebackgroundv1020-から試作)）                                                                          | `src?` `dim?` `fit?` `onerror?`                                                                                                                                                               |

`PageHeader` の `hideTitle` は既定 `false`。シェルに同じタイトルがある画面では `true` にすると、
内容側の `<h1>` を読み上げ用に残し、説明と操作だけを表示する。説明も操作もない場合は可視の行を作らない。
テンプレートのシェル内画面はこの指定を使う。ログイン・帳票本文・UI 部品の見本にはそれぞれの見出しを表示する。

メニュー部品（段階 2a。`popover` API を前提にする）:

| 部品            | 役割                                                                                                                                             | props / snippet                                                                      |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------ |
| `Menu`          | トリガーから開く 1 階層のドロップダウン（`popover="auto"` + `role="menu"`、↑↓・Home・End）。`trigger` を省くと座標で開く文脈メニュー（`openAt`） | `label` `placement?`(`'bottom-start'`/`'bottom-end'`) `trigger?`(snippet) `children` |
| `MenuGroup`     | 見出し付きの項目グループ（`role="group"`）                                                                                                       | `label` `children`                                                                   |
| `MenuItem`      | メニュー項目（`role="menuitem"`、ローヴィングフォーカス。`disabled` は `aria-disabled`）                                                         | `label` `icon?` `danger?` `disabled?` `onSelect`                                     |
| `MenuSeparator` | 区切り線                                                                                                                                         | なし                                                                                 |

`trigger` snippet は `aria-haspopup`・`aria-expanded`・`onclick`・`onkeydown` を props で受け取る
ので、ボタンに `{...props}` で展開する。項目を選ぶとメニューは閉じ、フォーカスはトリガーへ戻る。

日付・時刻の入力（[date-time-pickers.md](../../docs/design/date-time-pickers.md) PR-1・PR-2・PR-5・PR-6。`popover` API を前提にする）:

| 部品              | 役割                                                                                                                                                      | props                                                                                                                                                                                                                                                                                                                                      |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `DateInput`       | 直接打てる入力欄 ＋ 横のボタンで開くカレンダー（`role="dialog"` + `aria-modal`、矢印・Home・End・PageUp/Down・Enter・Esc）                                | `value`(`'YYYY-MM-DD'`/`null`、bindable) `onValueChange?` `text?` `onTextInput?` `id?` `label?` `describedBy?` `invalid?` `disabled?` `readonly?` `min?` `max?` `isDateDisabled?` `locale?` `weekStartsOn?` `messages?` `onkeydown?` `onblur?` `inputEl`(bindable)                                                                         |
| `TimeInput`       | 直接打てる入力欄 ＋ 時刻の一覧（`role="combobox"` + `role="listbox"`、フォーカスは入力欄のまま `aria-activedescendant`。↓・Alt+↓ で開く、↑↓・Enter・Esc） | `value`(`'HH:mm'`/`null`、bindable) `onValueChange?` `text?` `onTextInput?` `id?` `label?` `describedBy?` `invalid?` `disabled?` `readonly?` `min?` `max?` `step?` `messages?` `onkeydown?` `onblur?` `inputEl`(bindable)                                                                                                                  |
| `DateTimeInput`   | 入力欄 1 つ ＋ カレンダーと時刻の一覧を並べたダイアログ 1 枚（`role="dialog"`。日を選ぶと一覧へ、時刻を選ぶと値が決まって閉じる）                         | `value`(`'YYYY-MM-DDTHH:mm'`/`null`、bindable) `onValueChange?` `text?` `onTextInput?` `id?` `label?` `describedBy?` `invalid?` `disabled?` `readonly?` `min?` `max?` `isDateDisabled?` `step?` `locale?` `weekStartsOn?` `messages?` `onkeydown?` `onblur?` `inputEl`(bindable)                                                           |
| `DateRangeInput`  | 開始日・終了日の 2 つの `DateInput` を `role="group"` でまとめる（両端とも含む日。範囲の強調表示はしない）                                                | `value`(`{ from, to }`、各端は `'YYYY-MM-DD'`/`null`、bindable) `onValueChange?` `onTextInput?(end, text)` `id?` `label?` `labelledBy?` `describedBy?` `invalid?` `disabled?` `readonly?` `min?` `max?` `isDateDisabled?` `locale?` `weekStartsOn?` `messages?` `orientation?` `onkeydown?` `onblur?` `fromInputEl`・`toInputEl`(bindable) |
| `DatePicker`      | 拡張の日付入力（#910）。`DateInput` と同じ入力欄に、月を 2 つ並べるカレンダー                                                                             | `DateInput` と同じ（`text`・`onTextInput` の外部持ちなし）＋ `months?`(`1`/`2`、既定 `2`)                                                                                                                                                                                                                                                  |
| `DateRangePicker` | 拡張の期間入力（#910）。開始日・終了日の 2 つの入力欄と、期間を続けて選ぶ 1 つのカレンダー（月を 2 つ並べる）                                             | `DateRangeInput` と同じ（`orientation` なし）＋ `months?`(`1`/`2`、既定 `2`)                                                                                                                                                                                                                                                               |

値は `YYYY-MM-DD`（タイムゾーンを持たない日付）か `null`。手入力は blur・Enter で解析し、通れば正規の形に直す
（`2026/11/7`・`20261107`・全角・`11/7`（今年）も可。`11/07/2026` のような年月日の順でない形は受け付けない）。
通らない文字列はそのまま残し、値は変えない（エラーの表示は親が `invalid` で出す）。`min`・`max`・`isDateDisabled` の日は
カレンダーで選べない（手入力の範囲検査は親の役目）。閉じるとフォーカスは入力欄へ戻る。月名・曜日名・読み上げの日付は
`Intl.DateTimeFormat(locale)`（既定 `'ja-JP'`）、週の始まりは `weekStartsOn` → ロケールの週の情報 → 日曜。
文言（`datePicker*`・`dateFormatHint`）の既定は日本語で、多言語化するアプリは `messages` で渡す。
`onblur` は入力欄・ボタン・カレンダーの全体からフォーカスが出たときだけ呼ぶ。カレンダーの中のキーと、部品の中の
`pointerdown` は外へ伝えない（グリッドのセル編集に組み込むための約束。設計書 §5.8）。

カレンダーの見出し（「2026年11月」）はボタンで、年・月を大きく動かせる（#908・#920。`DateInput`・`DateTimeInput`・`DateRangeInput`・
`DatePicker`・`DateRangePicker` で同じ）。見出しを押すとその年の 12 か月（3 列×4 行）、その見出し（年）を押すと 12 年（2020〜2031 のように
10 年の区切りから）の格子になり（一段ずつ広げる）、年を選ぶと
その年の月、月を選ぶとその月の日（日はそのまま。無い日は月末、範囲の外は端へ寄せる）に戻る。前後のボタンは月の表示で 1 年、
年の表示で 12 年ずつ。キーは日の格子と同じ作法（矢印で 1 つ・1 行、Home・End で行の端、PageUp/Down で 1 ページ、Enter・Space で
選ぶ）で、Esc は一段戻る（年 → 月 → 日。日の表示の Esc は今までどおり閉じる）。今日・選択中の月／年は日と同じ見た目で、
`min`・`max` の外にまるごと出る月・年は `aria-disabled` で選べない。開くといつも日の表示。文言は `datePickerChooseMonth`・
`datePickerChooseYear`（見出しのボタンの説明）・`datePickerPrevYears`・`datePickerNextYears`・`datePickerYearRange(start, end)`。

時刻の値は `HH:mm`（00:00〜23:59、24 時間、タイムゾーンなし）か `null`。手入力は `9:30`・`0930`・`930`・`9`・全角も可で、
blur・Enter で正規の形に直す。表示は全ロケールで `HH:mm`（ロケールの 12 時間制に従わない）。`step`（分）を指定すると一覧は
0:00 からその刻み、省略すると 30 分刻み（どちらも 23:59 を越えて翌日へは回らない）。手入力は任意の分を受け付け、刻み・`min`・`max` の
検査は親の役目（`isOnTimeStep`・`isOutOfRange`）。一覧では `min`・`max` の外の時刻を `aria-disabled` にして選べなくする。
一覧を開くと値（打ちかけの文字列が解析できればそれ）に一番近い項目を指し、一覧の中だけをスクロールして見せる。横のボタンは
マウス用（`tabindex="-1"`）。文言（`timePickerOpen`・`timePickerList`・`timeFormatHint`）の既定は日本語。`onblur`・`pointerdown` の
約束は `DateInput` と同じ（一覧を開いてもフォーカスは入力欄から動かない）。

日時の値は `YYYY-MM-DDTHH:mm`（タイムゾーンを持たない壁時計の時刻）か `null`。入力欄は空白区切り（`2026-11-07 09:30`）で
見せ、手入力は日付と時刻を空白か `T` でつないだもの（`2026/11/7 9:30`・`11/7 930`・全角も可。秒付き・日付だけは受け付けない）。
ダイアログはカレンダー（`DateInput` と同じ。内部の `MonthCalendar.svelte` を共有）と時刻の一覧（`role="listbox"`、フォーカスが
入る。↑↓・Home・End・Enter・Space）。日を選ぶ（「今日」も）と値は変えずに一覧へ移り、時刻を選ぶとその日の時刻を値にして閉じる。
`min`／`max` は日時で、カレンダーではその日付の外を、一覧では端の日のはみ出す時刻を選べなくする。刻み・範囲の検査は親の役目。
文言（`dateTimePicker*`・`dateTimeFormatHint`、カレンダーと一覧は `datePicker*`・`timePickerList`）の既定は日本語。約束は
`DateInput` と同じ。

期間（PR-6）は `DateRangeInput`。2 つの入力欄の名前は `dateRangeStart`・`dateRangeEnd`（既定「開始日」「終了日」）、まとまりの
名前は `label`（`aria-label`）か `labelledBy`（`aria-labelledby`、こちらが優先）。値は両端とも含む日の `{ from, to }` で、
開始と終了の前後は検査しない（親の役目。グリッドの絞り込みは「終了日は開始日以降」を出して適用しない）。半開区間への
変換（終了日の翌日を送る）は部品の外、`@banto/grid-svelte` の `dateRangeToBetween` の 1 か所で行う。各入力欄の挙動・約束は
`DateInput` のまま。`onblur` は 2 つの入力欄の全体からフォーカスが出たときだけ、`pointerdown` はまとまりの外へ伝えない。
`orientation="vertical"` で縦に積む（幅の狭いポップオーバー向け）。

**シンプルと拡張の使い分け（#910）**

日付の部品は 2 系統ある。**シンプル**（`DateInput`・`DateTimeInput`・`DateRangeInput`）は 1 か月のカレンダーで、表の
セル編集・絞り込み・狭いポップオーバーの中など、場所を取らずに 1 日を選ぶ所に使う。**拡張**（`DatePicker`・
`DateRangePicker`）は月を 2 つ並べるカレンダー（600px 以下の画面では 1 つ）で、月末をまたぐ予約・期間など、
前後の月を見ながら選ぶ所に使う。期間を 1 つのカレンダーで選びたいなら `DateRangePicker`。

- `DatePicker` の props・値・手入力・キー・約束は `DateInput` と同じ（`text` は無い）。`months`（`1` か `2`、既定 `2`）で
  並べる月の数を決める。文言は `DateInput` と同じ `datePicker*`・`dateFormatHint`。
- `DateRangePicker` の入力欄・値・名前は `DateRangeInput` と同じ（`{ from, to }`、`dateRangeStart`・`dateRangeEnd`、`label` /
  `labelledBy`、手入力は各欄の blur・Enter で確定、前後は検査しない）。違いはカレンダーが 1 つなこと: 1 回目に押した日が
  開始、2 回目が終了（開始より前を押すと入れ替える）。2 回目までは、ポインターを乗せた日（キーボードではフォーカスの日）
  までを仮の期間として塗る。キーは日の格子と同じで、Enter で開始、もう一度 Enter で終了。Esc は一段上の表示へ戻り、
  日の表示では閉じる（開始だけ選んだ途中は捨てる）。閉じるとフォーカスは開いた元の入力欄へ（ボタンからは開始日）。
  端に選べるのは `min`・`max` の内で `isDateDisabled` でない日（間の日は問わない）。期間は `aria-selected`（グリッドは
  `aria-multiselectable`）。文言は `dateRangePickerOpen`・`dateRangePickerChange(from, to)`・`dateRangePickerDialog`・
  `dateRangePickerPickStart`・`dateRangePickerPickEnd(from)`（ダイアログの下の案内。読み上げる）と、`DateRangeInput` の文言。
  期間の両端の日は、日の名前に「開始日」「終了日」（同じ日は「開始日・終了日」）が付く: `dateRangePickerDayStart(date)`・
  `dateRangePickerDayEnd(date)`・`dateRangePickerDayBoth(date)`（`date` は日の全文。仮の期間の間は起点の日だけが開始日）。
  `orientation` は無い。よく使う期間のボタン（今週・今月など）は持たない（アプリごとに違うため）。

入力欄の幅は CSS カスタムプロパティで調整できる（公開の調整点）: `DateInput`・`DatePicker` と `DateRangeInput` の各欄は
`--banto-date-input-width`（既定 `11em`）、`DateRangePicker` は 2 つの欄とボタンを合わせて `--banto-date-range-picker-width`
（`18em`）、`TimeInput` は `--banto-time-input-width`（`7.5em`）、`DateTimeInput` は
`--banto-datetime-input-width`（`15em`）。祖先の要素で上書きする（`100%` で親の幅に合わせる）。高さは `--banto-control-height`。
`@banto/grid-svelte` のセル編集はこの 3 つの幅を `100%` にし、高さを行に収める。

解析・暦の純粋関数（`parseDateText`・`parseIsoDate`・`isIsoDate`・`addDays`・`addMonths`・`addYears`・`dayOfWeek`・
`monthGrid`・`clampDate`・`isOutOfRange`・`todayDate`・`resolveWeekStart`・`formatFullDate` など、時刻は `parseTimeText`・
`parseIsoTime`・`isIsoTime`・`timeOptions`・`isOnTimeStep`・`nearestTime`・`timeToMinutes`・`minutesToTime` など）も公開する
（`Date.parse` を使わず、文字列の大小 = 日付・時刻の前後で比べる）。

コマンドパレット（段階 2b）:

| 部品             | 役割                                                                              | props                                                                                               |
| ---------------- | --------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `CommandPalette` | 検索欄 + グループ見出し付きの一覧のモーダル（`role="dialog"` + combobox/listbox） | `open`(bindable) `items` `search?` `recentIds?` `onExecute` `onClose?` `focusFallback?` `messages?` |

パッケージが持つのは**表示と操作だけ**。どのコマンドがあるか・実行のしかた・`Ctrl+K` の配線・
セッションごとの扱い・最近使った項目の記録・失敗の通知はアプリが持ち、props とコールバックで渡す。

- **項目**（`CommandPaletteItem`）: `id`・`title`・`group?`（見出し）・`keywords?`（検索だけに使う語）・
  `icon?`・`disabled?`（表示するが選べない。↑↓ で飛ばす）・`shortcut?`（右端の表示だけ）。
  `@banto/admin-core` の `PaletteCommand` と構造的に合うので、その配列をそのまま渡せる
  （`onExecute` には渡した同じオブジェクトが返る）。表示してよい項目だけを渡す（権限の判定はアプリ）。
- **検索**: 既定は `defaultCommandPaletteSearch`（`title`・`keywords` の大文字小文字を区別しない
  部分一致、並びは渡した順）。`search(query, items)` で差し替えられる（admin-template は admin-core の
  `searchCommands` で点数順・最近使ったものを優先）。結果はグループごとに、最初に出た順でまとめる。
- **最近使ったもの**: `recentIds` を渡すと、検索が空のときにその順で先頭へ「最近使ったもの」の
  見出しで出す（同じ項目は元のグループに重ねて出さない）。記録はアプリのストアで持つ。
- **実行**: Enter かクリックで `onExecute(item)`。Promise を返せば終わるまで行を無効にし、その後に
  閉じる。失敗の扱い（通知など）は `onExecute` の中で行う（reject はパッケージで捕まえない）。
  実行の完了前に Esc で閉じて開き直した場合、古い実行の完了は新しいパレットを閉じない。
- **閉じる**: Esc・パレットの外の pointerdown・実行の後に `open` を `false` にし、`onClose(reason)`
  （`'escape' | 'outside' | 'execute'`）を呼ぶ。開くたびに中身を作り直す（検索語・選択は残らない）。
- **キーボード**: ↑↓ で選択（端で折り返す。`disabled` は飛ばす。選べる項目が無いときは何も選ばず Enter も何もしない）、Enter で実行。マウスを乗せた行が
  選択になる（キーボードの選択と同じ見た目、`--banto-surface-hover`）。Home/End は検索欄の
  カーソル移動のまま（奪わない）。
- **フォーカス（標準の振る舞い）**: 開いている間は**フォーカスを閉じ込める**（Tab は中で折り返し、
  外へ出たフォーカスは検索欄へ引き戻す）。閉じたら**開いた時にフォーカスがあった要素へ戻す**
  （消えている・`inert` の中・見えないなら `focusFallback()` の要素へ。無ければ動かさない）。
  **Esc は window で受ける**のでフォーカスの位置に関係なく閉じる。閉じるときは
  `preventDefault()` する（下の層は `event.defaultPrevented` を見て譲れる）。すでに消費された Esc と、
  手前に見えている層（`role="dialog"`・`role="menu"`・`data-esc-layer` で z-index が大きいもの、
  開いている popover、z-index が同じなら文書順で後ろのもの）があるときは譲る。
- **置き場所**: オーバーレイは `position: fixed`。`transform`・`filter`・`backdrop-filter` を持つ
  要素の中に置くと、その要素が基準になって画面全体を覆わなくなるので、レイアウトの直下など外側に置く
  （`SurfaceCard`・`Modal`・`Drawer` は、中にモーダルが出ている間は glass のぼかしを外すので閉じ込めない）。

`StatusBadgeVariant`（`'neutral' | 'success' | 'warning' | 'danger' | 'info'`）と
`UiIconComponent`（`icon` に渡せる部品の型）、`UiMessages` / `defaultUiMessages`、
`CommandPaletteItem`・`CommandPaletteCloseReason`・`defaultCommandPaletteSearch`、トーストの
`createToastStore`・`DEFAULT_TOAST_DURATION_MS` と型 `Toast`・`ToastAction`・`ToastKind`・`ToastPushOptions`・`ToastStore`・
`ToastStoreOptions`、`Modal`・`Drawer` の型 `ModalProps`・`DrawerProps`・`OverlayProps` と層の補助
（下の「層の補助」）も export する。

トースト（段階 2c。**パッケージ唯一の `.svelte.ts`** を含む）:

| 部品 / 関数          | 役割                                                      | 引数                                |
| -------------------- | --------------------------------------------------------- | ----------------------------------- |
| `createToastStore()` | トーストのストア（runes）。`toasts`・`push`・`dismiss`    | `{ autoDismissMs?, maxToasts? }`    |
| `ToastHost`          | ストアを固定表示する部品（ルートのレイアウトに 1 つ置く） | `store` `messages?`（`toastClose`） |

- **`push(kind, message, options?)`** は id（文字列）を返す。`kind` は `'success' | 'error' | 'info' | 'warning'`
  （admin-core の `NotificationKind` と構造的に同じ）。`options`: `action?: { label, onAction }`・
  `durationMs?`・`id?`。
- **自動で消す**: 既定 4000ms。**`error` だけは既定で消えず、閉じるまで残る**（#1326）。`autoDismissMs`（ストア全体、
  `error` を含む）か `durationMs`（1 件）で時間を指定すれば、それに従う（`0`・負・`Infinity` は消さない）。
  残るトーストは、同じ `kind`・同じ文をもう一度出すと重ねず 1 つにする（新しい id で出し直すので、もう一度
  読み上げる。明示の `id` とアクション付きは対象外）。
  `dismiss` すると時間の数えも止まる。既に出ている `id` を渡すと、その場で置き換えて時間を数え直す
  （明示の `id` は意図した置き換え用。`id` を省くと `toast-N` を自動で振り、いま出ているどの `id` とも重ならない）。
  `maxToasts` を超えると、時間で消えるトーストの古いものから先に消し、無ければいちばん古いものを消す
  （既定は無制限）。**例外**: いま出したトーストは追い出さないので、`maxToasts: 1` では未読の `error` も次の
  `success` で消える（エラーを残すなら 2 以上にする）。
- **アクション**: 押すと `onAction` を呼び、例外でもそのあとで閉じる。閉じた後（時間切れ・二度押し）は呼ばない。
  ボタンは `data-testid="toast-action-<id>"`。
- **読み上げ**: 常設の 2 つの領域に分ける。`error`・`warning` は `role="alert"`（`aria-live="assertive"`）、
  `success`・`info` は `role="status"`（`aria-live="polite"`）。閉じるボタンは `messages.toastClose()` の名前。
  アクション・閉じるはどちらも普通の `<button>`（Tab で届く）。
- **置き場所**: 右下の固定。CSS 変数 `--banto-toast-right`・`--banto-toast-bottom`（既定 `1rem`）で動かす。
  画面の下をしばらく占めるもの（`@banto/grid-svelte` の一括操作バー）は `--banto-toast-avoid-bottom`
  （画面の下端からその上端までの高さ）を置き、トーストはその上に、残った空きに収まる高さで出る（`--banto-toast-bottom` は上書きしない）。
  バーの上の空きが 120px 未満のときはバーが値を置かず、トーストはバーに重なることがある（画面の外に出ると閉じられないため）。
  重なりは `--banto-z-toast`。高さは画面の半分まで。`alert` の領域が上、`status` の領域が下で、それぞれが
  スクロールする（新しいものが下）。エラーが溜まっていても、また上へスクロールして読んでいる間でも、新しい
  `success`・`info` は見える（エラーがある間の `status` は画面の 4 分の 1 まで）。閉じるボタンにフォーカスが
  あるときに同じエラーがもう一度来たら、フォーカスは新しいトーストの閉じるボタンへ移る。
  モーダルが開いている間はボタンが `inert` になり、トースト全体がクリックとタッチを下へ通す。
- **ストアが `.svelte.ts`**: `@banto/ui` を使う派生アプリは Vite の **`optimizeDeps.exclude` に `'@banto/ui'` を足す**
  （[ADR-0007](../../docs/adr/0007-derived-app-dev-optimizer-exclude.md)）。足さないと `pnpm dev` が 500 になる。

```ts
// アプリ側: ストアを 1 つ作り、admin-core の Notifier につなぐ
import { createToastStore } from '@banto/ui';
export const toastStore = createToastStore();
// setup.ts: const notifier = { notify: (kind, message) => toastStore.push(kind, message) };
toastStore.push('info', '削除しました', { action: { label: '取り消し', onAction: undo } });
```

```svelte
<ToastHost store={toastStore} messages={{ toastClose: () => '閉じる' }} />
```

モーダルとドロワー（段階 4。banto-industrial の banto-hub の部品を props ごと移したもの）:

| 部品     | 役割                                                                                       | 既定の `width` |
| -------- | ------------------------------------------------------------------------------------------ | -------------- |
| `Modal`  | 中央のダイアログ（fade + scale）。作成のウィザードなど、前後の画面を見ずに済む一方向の作業 | `'560px'`      |
| `Drawer` | 右端の全高のパネル（fade + 横から）。一覧を見ながら直す編集                                | `'480px'`      |

props は 2 つで同じ（型 `OverlayProps`）:

| prop                   | 型                                       | 意味                                                                                                     |
| ---------------------- | ---------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `open`                 | `boolean`                                | 出すか。**親が持つ**（部品は書き換えない。`onclose` で `false` にする）                                  |
| `title?`               | `string`                                 | 見出し（`<h3>`）とダイアログの名前（`aria-label`）。名前が要るので渡す                                   |
| `width?`               | `string`                                 | CSS の長さ（`'36rem'` など）。画面の幅から 2rem 引いた値を超えない（狭い画面でも収まる）                 |
| `closeOnOverlayClick?` | `boolean`                                | 背景（スクリム）そのもののクリックで閉じるか。既定 `true`。パネルの中のクリックでは閉じない              |
| `onclose?`             | `() => void`                             | 閉じてよいと決まったときに 1 回呼ぶ                                                                      |
| `onRequestClose?`      | `() => boolean`                          | Esc・背景・× のどれでも閉じる前に聞く。`false` で開いたまま（未保存の破棄確認・処理中の抑止）            |
| `dirty?`               | `boolean`                                | 未保存の入力があるか。`true` の間は **Esc と背景のクリックでは閉じず** `onBlockedClose` を呼ぶ。× は通す |
| `onBlockedClose?`      | `() => void`                             | `dirty` で Esc・背景が止められたことの通知（トーストで「× で閉じる」と案内するなど）                     |
| `focusFallback?`       | `() => HTMLElement \| null \| undefined` | 閉じたときに開いた元が消えている・`inert`・見えないときのフォーカスの行き先。無ければ動かさない          |
| `messages?`            | `UiMessages`                             | `overlayClose`（× の名前と title。既定 `'閉じる'`）                                                      |
| `children?`            | snippet                                  | 本文                                                                                                     |

- **閉じる経路は 1 つ**: Esc・背景のクリック・× は同じ処理を通り、`onRequestClose` → `onclose` の順。
  閉じると決めた後（閉じる動きの最中）に × をもう一度押しても、`onRequestClose` は二度聞かない。
- **フォーカス**: 開いたら最初のフォーカスできる要素（見出しの ×）へ移す。開いている間は閉じ込める
  （Tab は中で折り返し、外へ出たフォーカスは引き戻す）。閉じたら開いた時にフォーカスがあった要素へ戻す
  （同じ更新で消えた要素へは戻さず `focusFallback()` へ）。
- **Esc は手前の層から 1 つずつ**: Esc は window で受け、閉じるときは `preventDefault()` する。消費済みの
  Esc と、手前に見えている層（z-index が大きい・同じなら文書で後ろ・中に置いた自分の z-index を持つ層・
  開いている popover）には譲る。`Drawer` の本文の中に `Modal` を置けば、Esc はまず `Modal` を閉じる。
  `CommandPalette`（`--banto-z-overlay`）は `Modal`・`Drawer`（`--banto-z-modal`）より手前。
- **見た目**: 背景 `--banto-scrim`、面 `--banto-surface-overlay`（glass の `--banto-backdrop` が効く）、
  影 `--banto-shadow-lg`。動きは CSS で、長さと緩急はテーマの `--banto-duration-fast`・`--banto-duration-base`・
  `--banto-ease-out`（`prefers-reduced-motion` では 0ms）。閉じる動きのあいだは層を残し、もう無い層として扱う
  （`inert` にするので Tab・クリックも届かない）。止まっているパネルは `transform: none` なので、本文に置いた
  `Modal` は画面全体を覆って中央に出る。
- **置き場所**: `CommandPalette` と同じく `position: fixed`。`transform`・`filter`・`backdrop-filter` を
  持つ要素の中に置かない。glass の `SurfaceCard`・`Modal`・`Drawer` とドックの面・窓は、中にモーダル
  （`aria-modal="true"`）が出ている間は自分のぼかしを外すので、中に置いた `Modal` も画面全体を覆う。
  `Drawer` の本文に `Modal` を置く場合、パネルに `transform`・`filter` を足したアプリの CSS があると、
  `Modal` の背景が `Drawer` の範囲になり、その外側のクリックは `Drawer` 自身の背景に当たる。
  それでも**手前に層がある間は背景のクリックでは閉じない**（Esc と同じく
  譲る）ので、中の `Modal` の `dirty`・`onRequestClose` を飛ばして一緒に閉じることはない。
- **非モーダルの右ペインは持たない**: banto-hub のタグ編集の右ペイン（広い画面）はページ側の分割表示で、
  この部品ではない。狭い画面ではページが `Modal`・`Drawer` に切り替える。

```svelte
<script lang="ts">
	import { Drawer } from '@banto/ui';

	let open = $state(false);
	let draft = $state('');
	const dirty = $derived(draft !== '');
</script>

<button type="button" onclick={() => (open = true)}>編集</button>
<Drawer
	{open}
	title="接続の編集"
	{dirty}
	onRequestClose={() => !dirty || window.confirm('変更を破棄しますか？')}
	onBlockedClose={() =>
		toastStore.push('info', '未保存の変更があります。閉じるには × を押してください。')}
	onclose={() => {
		open = false;
		draft = '';
	}}
>
	<input bind:value={draft} />
</Drawer>
```

### 確認ダイアログ（`ConfirmDialog`・`ConfirmHost`・`createConfirmStore`）

`window.confirm` の代わりのページ内ダイアログ。形はトーストと同じで、ストアを 1 つ作り、`ConfirmHost` を
ルートレイアウトに 1 つ置くと、どのハンドラからも `await confirmStore.confirm({ ... })` で聞ける
（確定は `true`、キャンセル・Esc・背景・× は `false`）。

```ts
// アプリ側: ストアを 1 つ作る
import { createConfirmStore } from '@banto/ui';
export const confirmStore = createConfirmStore();
// ハンドラ: if (!(await confirmStore.confirm({ title: '削除しますか？', danger: true }))) return;
```

```svelte
<ConfirmHost store={confirmStore} />
```

| `confirm()` の引数              | 型        | 意味                                                                                                                                 |
| ------------------------------- | --------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `title`                         | `string`  | 見出しとダイアログの名前（必須）                                                                                                     |
| `message?`                      | `string`  | 本文。改行（`\n`）は保つ                                                                                                             |
| `confirmLabel?`・`cancelLabel?` | `string`  | ボタンの文言。既定は `messages` の `confirmOk`（`OK`）・`confirmCancel`                                                              |
| `danger?`                       | `boolean` | 確定ボタンを危険な見た目にする。既定 `false`                                                                                         |
| `requireText?`                  | `string`  | この文字列を入力するまで確定できない（ユーザーの削除など戻せない操作用）。前後の空白は無視して比べるので、空白だけの文字列は渡さない |

- 聞けるのは一度に 1 つ。開いている間に次を聞くと、前の問いは `false` になる。
- ページを移るときは `confirmStore.cancel()` を呼ぶ（SvelteKit の `beforeNavigate` など）。
  呼ばないと、離れたページのハンドラが後から続きを実行しうる。
- `ConfirmDialog` を直接使う場合は `open` を親が持ち、`title`・`onconfirm`・`oncancel` を渡す
  （上の引数のほか `width?`（既定 `28rem`）・`children?`）。開いたまま別の問いに替えるときは `requestKey` も変える
  （前の入力を消し、フォーカスを戻す）。
- 文言の差し替えは `messages`（`UiMessages`）。ストアが `.svelte.ts` なので、上の
  `optimizeDeps.exclude` はここでも要る。

### 層の補助

`CommandPalette`・`Modal`・`Drawer` が使う Esc とフォーカスの補助（`src/layering.ts`）を、アプリが自前の層
（狭い画面で退避するツリー・コンテキストメニュー・ページの Esc）に使えるよう公開している。仕組みは 1 つで、
層の約束（banto-industrial #378 / #381 の 7 項目と、#1055 の 8 項目め = モーダルな層の外側を `inert` にする）はファイル冒頭にある。

| export                                  | 役割                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `hasVisibleLayerAbove({ except? })`     | 手前に見えている層があるか。`except` に自分の層の要素を渡す。省くと（自分が層でないとき）層が 1 つでもあれば真                                                                                                                                                                                                                                                                                                                                                                              |
| `hasVisibleMenuLayer({ except? })`      | 見えている `role="menu"` があるか（メニューの上にパレットを開かない、など）。`except` を渡すとその層より手前のものだけ                                                                                                                                                                                                                                                                                                                                                                      |
| `hasVisibleModalLayer({ except? })`     | 見えている**モーダルな層**（`aria-modal="true"`）があるか。非モーダルの `role="dialog"`（dock の浮動 window）・`data-esc-layer`・メニューは数えない。`except` を渡すとその層自身と下の層は数えない                                                                                                                                                                                                                                                                                          |
| `attachFocusTrap(panel)`                | フォーカスを閉じ込める。外す関数を返す                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `trackModalLayer(layer, { backdrop? })` | モーダルな層（`aria-modal="true"` の要素）が開いていると知らせる。登録された層のうちいちばん上のものの外側が `inert` になる（クリック・フォーカス・支援技術から外れる）。返る関数で取り消す（閉じ始めたらすぐ、フォーカスを戻す前に）。閉じる順は問わない。元から `inert` の要素・アプリが後から `inert` を書いた要素は外さない。知らせの要素（`aria-live`・`role="status"` など）は止めず、その中の操作部だけ止める。`backdrop` は、層の祖先でないスクリム（兄弟）を背景から外す。ADR-0038 |
| `MODAL_EXEMPT_ATTR`                     | `data-modal-exempt`。モーダルの外側でも `inert` にしない要素に付ける（どのモーダルよりも上に描き、開いている間も使うもの。touch-keys のキーには付いている。`ToastHost` には付けない: トーストの文は読まれ、ボタンはモーダルの間 `inert`）                                                                                                                                                                                                                                                   |
| `focusablesIn(panel)`                   | Tab で届く要素（`tabindex="-1"`・`:disabled`（無効な `fieldset` の中も）・`inert`・レイアウトされていないものを除く）                                                                                                                                                                                                                                                                                                                                                                       |
| `restoreFocus(target, fallback?)`       | `target` へ戻す。戻せなければ `fallback()` が返す要素へ（何も返さない `fallback` は自分で動かしてよい）                                                                                                                                                                                                                                                                                                                                                                                     |
| `canRestoreFocusTo(el)`                 | 戻せるか（接続・`<body>` でない・`inert` の外・見える）                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `effectiveZIndex(el)`                   | 祖先をたどった実際の z-index                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `isCloseAllowed(source, dirty)`         | `dirty` のとき Esc・背景では閉じない判定（型 `OverlayCloseSource`）                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `LAYER_SELECTOR`・`MENU_LAYER_SELECTOR` | 層とみなす要素（`role="dialog"`・`role="menu"`・`data-esc-layer`）                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `MODAL_LAYER_SELECTOR`                  | モーダルな層（`[aria-modal="true"]`）                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `LAYER_MARKER_ATTR`                     | `data-esc-layer`。role を名乗らない層に、開いている間だけ付ける                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `LAYER_INACTIVE_ATTR`                   | `data-layer-inactive`。閉じる動きの最中の層に付ける（もう無い層として扱う）                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `FOCUSABLE_SELECTOR`                    | フォーカスできる要素のセレクタ                                                                                                                                                                                                                                                                                                                                                                                                                                                              |

### コマンドとショートカット（#435-a）

操作の定義（`CommandSpec`）と、キーを受けてよいかの判定・dispatcher（`src/shortcut.ts`、
docs/design/shared-primitives-upstream-plan.md §3.6）。キーの配線（window の `keydown`）と command の一覧は
アプリが持つ。`@banto/admin-core` の `PaletteCommand` はそのまま `CommandSpec` として渡せる（構造的に互換）。

```ts
import { createShortcutDispatcher, formatShortcut } from '@banto/ui';

const shortcuts = createShortcutDispatcher(); // platform は navigator から（'mac' | 'other' を渡してもよい）
const off = shortcuts.register('page', [
	{
		id: 'record.save',
		title: m['record.save'](),
		shortcut: 'Mod+S', // Mod = Windows/Linux は Ctrl、macOS は Meta
		allowInEditable: true, // 入力欄の中でも受ける
		enabled: () => form.dirty, // 実行の直前にもう一度呼ばれる
		preventDefaultWhenDisabled: true, // 無効でもブラウザの「ページを保存」は出さない
		run: () => form.submit()
	}
]);
// <svelte:window onkeydown={(e) => shortcuts.handle(e)} />
formatShortcut('Mod+S', 'mac'); // '⌘S'（記号だけ。文言は持たない）
```

受けないとき（キーはブラウザと他のリスナーに残る）: IME の変換中（`isComposing`・`keyCode 229`）、
`defaultPrevented`、`repeat`（`allowRepeat` で受ける）、入力欄（文字入力の `input`・`textarea`・`select`・
`contenteditable`。`allowInEditable` で受ける）、モーダルな層かメニューが出ているとき（非モーダルの
`role="dialog"` では止めない。`ownerLayer` を渡した command は自分の層と下の層を数えない — パレットを開いた
まま Ctrl+K で閉じる、など）。`blockOnMenu: false` の command はメニューが出ていても止まらない（コンテキストメニューを開いたまま Ctrl+Z など。モーダルは今までどおり止める）。後から `register` した scope が優先し、`visible` が偽のものは次へ譲る。

| export                                                 | 役割                                                                                                        |
| ------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| `createShortcutDispatcher({ platform?, mod? })`        | `register(scope, commands)`（外す関数を返す）と `handle(event)`（処理したら `preventDefault` して真）       |
| `shouldHandleShortcut(event, spec)`                    | 上の保護だけを判定する（自前のキー処理用）                                                                  |
| `parseShortcut`・`matchShortcut`・`formatShortcut`     | `'Mod+Shift+K'` の解釈・照合・表示                                                                          |
| `mod: 'either'`                                        | `Mod` を Ctrl・Meta のどちらでも一致させる（両方押しは不一致。表示は platform のまま）。既定は `'platform'` |
| `isEditableTarget(target)`・`detectShortcutPlatform()` | 入力欄の判定・`'mac' \| 'other'`                                                                            |

## WorkspaceBackground（v10.2.0 から。試作）

ワークスペースの最背面に置く、飾りだけの層（Issue #1000「ワークスペースの背景レイヤー」）。パネルが無い
場所（フローティングパネルを動かした跡など）に見える。試作なので、props の名前と見た目は変わることがある。

```svelte
<script lang="ts">
	import { DockHost } from '@banto/dock-svelte';
	import { WorkspaceBackground } from '@banto/ui';
	import plan from './plan.webp'; // アプリが用意した画像
</script>

<DockHost {dock} {panel}>
	{#snippet background()}
		<WorkspaceBackground src={plan} dim={0.6} />
	{/snippet}
</DockHost>
```

| prop      | 既定      | 意味                                                                                      |
| --------- | --------- | ----------------------------------------------------------------------------------------- |
| `src`     | なし      | 画像の URL。省略・空なら画像なし（テーマの背景色 `--banto-bg` だけ）                      |
| `dim`     | `0.5`     | 0（画像そのまま）〜 1（背景色だけ）。画像をテーマの背景色へ寄せる度合い。範囲の外は丸める |
| `fit`     | `'cover'` | 画像の収め方（`object-fit`）。`'contain'` は全体を収める                                  |
| `onerror` | なし      | 画像を読み込めなかったときに呼ぶ（引数は `src`）。層は背景色のまま                        |

- **既定は画像なし。** 読み込み中・読み込めない画像のときも、見えるのはテーマの背景色だけ（壊れた画像の印は
  出ない。画像は読み込み終わってから、`--banto-duration-slow` で現れる。`prefers-reduced-motion` では動かない）。
- **`dim` は画像の不透明度（`1 - dim`）。** テーマの背景色の上に重ねるので、暗いテーマでは暗く、明るいテーマでは
  明るく寄る。実行時のぼかしはしない。暗さ・ぼかしを作り込みたいときは、調整済みの画像を配る。
- **操作を受け取らない。** `aria-hidden`・`inert`・`pointer-events: none` なので、クリック・タッチ・フォーカス・
  読み上げの対象にならない。パネルの移動・リサイズ・前面への切替、Tab の順は背景が無いときと同じ。
- **画像はアプリが選ぶ。** Banto は画像を同梱しない（見本 `/theme-lab/workspace` の図は、その見本のために描いた
  汎用の SVG）。CSP の `img-src` は `'self' data: blob:` なので、アプリの静的ファイルか、ビルドに含めた画像を渡す。
- **読む面は不透明に保つ。** 一覧・入力・トレンドの描画面・ダイアログは、不透明な面（`--banto-surface-overlay`。
  Glass では `--banto-surface` が半透明なので使わない）の上に置く。この層は、アプリのキャンバスや設備図の背景（下流の部品が自分で描くもの）には触れない。
- **`DockHost` の外で使うとき。** 層は `position: absolute; inset: 0` で、いちばん近い positioned の祖先を埋める。
  `position: relative` の入れ物の**最初の子**に置き、中身はその上に positioned で重ねる（`DockHost` の
  `background` は、これを済ませた箱に描く）。
- テーマとの関係: `--banto-bg-image`（glass のページ全体のグラデーション。シェルの `body` が描く）とは別のもの。
  この層はプリセット（standard・glass・control-room）と明暗のどれでも同じに働く。glass では、半透明の
  ウィンドウ越しに背景がぼけて見える。

## 文書タブ（Tabs の閉じる操作・未保存、#1114）

エディタのように「開いている文書」をタブで並べるときの、`Tabs` の任意の機能。`TabItem` に `closable`・`dirty` を
付けたタブだけに効き、付けなければ `Tabs` の DOM・見た目・挙動は変わらない。

```svelte
<script lang="ts">
	import { Tabs, type TabItem } from '@banto/ui';

	let docs = $state([{ id: 'sheet-12', name: 'Sheet1', dirty: false }]);
	let selected = $state<string>();
	const tabs: TabItem[] = $derived(
		docs.map((d) => ({ id: d.id, label: d.name, closable: true, dirty: d.dirty }))
	);
	let tabsRef: Tabs;
	let openButton: HTMLButtonElement | undefined = $state();

	// 保存・破棄・中止はアプリが聞く。false と reject は「閉じない」。
	async function confirmClose(id: string): Promise<boolean> {
		const doc = docs.find((d) => d.id === id);
		if (!doc?.dirty) return true;
		const choice = await askSaveDiscardCancel(doc); // アプリの確認
		if (choice === 'cancel') return false;
		if (choice === 'save') await save(doc); // 失敗したら throw。エラーの表示はアプリ
		return true;
	}
</script>

<svelte:window
	onkeydown={(e) => {
		// アプリのショートカットも同じ経路を通す
		if (e.ctrlKey && e.key === 'w' && selected) {
			e.preventDefault();
			void tabsRef.requestClose(selected);
		}
	}}
/>

<Tabs
	bind:this={tabsRef}
	{tabs}
	bind:value={selected}
	label="開いている文書"
	{confirmClose}
	onclose={(id) => (docs = docs.filter((d) => d.id !== id))}
	emptyFocus={() => openButton}
>
	{#snippet panel(id)}<Editor docId={id} />{/snippet}
</Tabs>
{#if docs.length === 0}
	<button bind:this={openButton} type="button" onclick={openDocument}>文書を開く</button>
{/if}
```

- **`TabItem.closable`**: タブの隣に閉じるボタンを出し、タブの上の Delete でも閉じられる（`aria-keyshortcuts="Delete"`）。
  **`TabItem.dirty`**: 未保存の印（点）を出し、タブのアクセシブルな名前に「未保存」を足す（閉じるボタンの名前も
  「〜 を閉じる（未保存）」になる）。`dirty` だけを付けてもよい（閉じられないタブの未保存の印）。
- **閉じる経路は 1 つ**。閉じるボタン・Delete・`requestClose(id)`（`bind:this` で呼ぶ。アプリのショートカット用）は
  どれも「`confirmClose(id)` → 次の選択 → `onclose(id)`」を通る。
  - `confirmClose?: (id) => boolean | Promise<boolean>` — アプリの確認。`true` だけが「閉じる」。`false`（中止）と
    reject（保存の失敗など）は閉じない。**reject は `Tabs` が握りつぶす**ので、エラーの表示は `confirmClose` の中で
    アプリが行う。省略するとすぐ閉じる。
  - `onclose?: (id) => void` — 確定して、要求が古くなっていないときだけ呼ばれる。**ここでアプリが `tabs` から
    取り除く**（`Tabs` は配列を持たない）。
  - `requestClose(id): Promise<boolean>` — 閉じたら `true`、閉じなかったら `false`（reject しない）。
- **古い要求では閉じない**。確認を待つ間に、そのタブが `tabs` から消えた・`closable` でなくなったら、答えが
  `true` でも `onclose` を呼ばない（同じ id のタブが開き直されていても同じ）。確認中のタブへの 2 回目の要求は、
  新しい確認を出さず 1 回目の要求に合流する（同じ Promise を返す）。対象は id で決まるので、確認の間に `tabs` が
  入れ替わっても、選択中の別の文書を閉じることはない。**id は文書ごとに安定した値にする**（同名の文書があってよい）。
- **選択**: 選択中のタブを閉じると、次の有効なタブ、無ければ前の有効なタブを選ぶ（`onclose` の前に `value` を
  書き換え、`onchange` を呼ぶ）。選択していないタブを閉じても選択は変わらない。閉じる操作以外でタブが消えたときは、
  従来どおり最初の有効なタブになる（`onchange` は呼ばない）。
- **フォーカス**: 閉じる操作のときフォーカスがタブの列（タブ・閉じるボタン）か、閉じるタブのパネルの中に
  あったら、閉じた後に選択中のタブへ移す。タブが残らないときは `emptyFocus?: () => HTMLElement | null | undefined` が
  返す要素（アプリの空状態の操作）へ移す。それ以外の場所から `requestClose` を呼んだときは、フォーカスを動かさない
  （`await requestClose(id)` の後にアプリが決めてよい）。
- **閉じるボタン**はマウスと、スクリーンリーダーの読み進め用（`tabindex="-1"`。名前は「{タブの名前} を閉じる」）。
  キーボードは Delete を使う。クリックしてもタブは選択されない。タブの中にも tablist の中にも置かない
  （tablist の子はタブだけにする）ので、closable なタブがあるときは外枠が `.banto-doc-tabs` になり、その中の
  tablist（`.banto-tabs`）は `display: contents` になる。閉じるボタンは CSS の `order` でタブの直後に並ぶ。
  外枠に自分の CSS を当てるときは `.banto-doc-tabs` を対象にする。
- **IME**: 変換中のキー（`isComposing`、または `keyCode` が 229）は閉じる操作にしない。Mac のキーボードで
  Delete が無い機種は Fn+Delete になるので、アプリのショートカット（Cmd+W など）を `requestClose` に結ぶとよい。
- **文言**: `messages` の `tabClose(label)`・`tabCloseUnsaved(label)`・`tabUnsaved()`（既定は日本語）。
- **アプリの責任**: 下書きの本文、保存の確認の文言と画面、保存の失敗の表示、スクロール位置・カーソル・Undo の
  履歴と、閉じた文書の復元。`Tabs` が持つのは、閉じる要求の経路・選択・フォーカスだけ。

見本は admin-template の `/ui-demo/document-tabs`（同名の 3 文書。中止・保存の失敗・破棄／保存して閉じる・最後の
タブを閉じたときの空状態）。

## Wizard

手順の表示と移動操作をページや `Modal` に組み込む。動作例は `/ui-demo` の Wizard カードと `/ui-demo/wizard`。
入力 → 確認 → 完了の一覧作成の例は DB やサーバーを使わない。
実装は `apps/admin-template/src/routes/(app)/ui-demo/wizard/WizardSample.svelte` にある。

```svelte
<Wizard
	{steps}
	{current}
	messages={{ progress: labels.progress, back: labels.back, advance: labels[current] }}
	{busy}
	{error}
	disabled={!canAdvance}
	onback={canGoBack ? goBack : undefined}
	onadvance={advance}
>
	{#snippet children(step)}
		{#if step === 'input'}
			<label>{labels.name}<input bind:value={name} /></label>
		{:else}
			<p>{name}</p>
		{/if}
	{/snippet}
</Wizard>
```

- `steps` は表示順の `{ id, label }` 配列。文字列の ID は一意にし、`current` を必ず含める。
  手順一覧は現在地を示す。手順を飛ばすリンクは設けない。
- `onadvance` と `onback` は現在の ID を受け取る。呼び出し側が入力を検査し、成功時に
  `current` を変更する。変更時は内容が作り直され、見出しにフォーカスが移る。下書きは親に持つ。
- `busy` は処理を待つ前に親で立て、完了時に解除する。手順内の通常のフォーム部品と前後の
  ボタンが無効になる。リンクや独自の操作、モーダルを閉じる処理は親でも制御する。
- `disabled` は進む操作だけを止める。`error` には利用者向けの文を渡す。自動再試行はしない。
  実行結果が不明なときは状態を再確認するまで再送を止める。戻れない段階では `onback` を外す。
  `danger` はボタンの見た目を変える。権限や確認の判定は実行側で行う。

## Pagination（#1070）

前・次のボタンとページの表示（「1 / 3」）だけのページ送り。タッチパネルの監視画面向けで、
ページ番号の一覧は出さない。**制御された部品**で、行を切るのも `page` を持つのも利用側。
`BantoGrid` と組むときは、grid が行を切る（`pageSize`・`page`・`onPageChange`・`onPageInfoChange`）ので、
ページ数と件数は grid から受け取る:
[`@banto/grid-svelte` の README「ページ単位で表示する」](../grid-svelte/README.md#ページ単位で表示するpagesizepage1070)。

```svelte
<script lang="ts">
	import { Pagination } from '@banto/ui';

	let page = $state(1);
	let pageSize = $state(50);
	const pageCount = $derived(Math.ceil(rows.length / pageSize));
	// 絞り込みで行が減ると、持っている page が範囲を超えることがある。補正した値を
	// 行の切り出しと部品の両方に渡す（部品は表示だけ丸めるので、そろえるのは利用側）。
	const current = $derived(Math.max(1, Math.min(page, pageCount)));
	const shown = $derived(rows.slice((current - 1) * pageSize, current * pageSize));
</script>

<Pagination
	page={current}
	{pageCount}
	onPageChange={(next) => (page = next)}
	{pageSize}
	pageSizeOptions={[20, 50, 100]}
	onPageSizeChange={(size) => {
		pageSize = size;
		page = 1;
	}}
	totalCount={rows.length}
	label="アラーム履歴のページ"
/>
```

絞り込み（検索語・フィルタ）を変えたときは `page = 1` に戻す。

### 総数が分からないとき（`pageCount` なし）

履歴を「最後の連番より古い行から取る」形（カーソル）だと、全件数は返ってこない。`pageCount` を
省略して `hasNext` を渡すと、表示は「2 ページ」、「次へ」は `hasNext === true` のときだけ有効、
「前へ」は `page > 1` で有効になる（`page` は 1 に丸めるだけで上限は無い）。

```svelte
<script lang="ts">
	import { Pagination } from '@banto/ui';

	const pageSize = 50;
	let page = $state(1);
	let rows = $state<Row[]>([]);
	let hasNext = $state(false);
	let loading = $state(false);
	// 各ページの先頭に使ったカーソル（前のページに戻るために積む。利用側の責任）。
	let cursors = $state<(number | undefined)[]>([undefined]);

	async function go(next: number) {
		if (loading) return; // 取得中の操作は受けない（「前へ」もここで止まる）
		const cursor =
			next > page
				? // 次のページは「表示した最後の行」の連番から取る（余った 1 件の連番ではない）
					rows[rows.length - 1].seq
				: cursors[next - 1];
		loading = true;
		try {
			// pageSize + 1 件取る。余った 1 件は「次がある」ことを知るためだけに使う。
			const got = await fetchRowsOlderThan(cursor, pageSize + 1);
			// 成功したときだけ、まとめて更新する（失敗したら何も変えない。エラー表示は利用側）
			cursors[next - 1] = cursor;
			rows = got.slice(0, pageSize); // 表示は pageSize 件
			hasNext = got.length > pageSize;
			page = next;
		} finally {
			loading = false;
		}
	}
</script>

<Pagination {page} {hasNext} onPageChange={go} />
```

- 取得中は `go` が何もしない（連打は `go` の早期 return で止める）。応答前に受けると、
  `rows` が前のページのままなので、2・3 ページ目の両方に同じカーソルを送り、ページ数と行がずれる。
- `hasNext` は次のページがあるかどうかだけに使い、取得中に false にしない。押した「次へ」が無効になると、
  部品がフォーカスを「前へ」に移し、続けて Enter を押すと 1 つ前に戻ってしまう。待っていることを
  伝えるなら、部品の外に別の表示を足す。
- 次のページのカーソルは **表示した最後の行**（`pageSize` 件目）の連番。余分に取った 1 件目の連番を
  使うと、1 行飛ぶ。50・51・100 件ちょうどの境界でも、空のページや飛ばした行が出ない。
- 前のページに戻るためのカーソルを積む（上の `cursors`）のは利用側の責任。部品は `page` と
  `onPageChange` しか知らない。
- 読み上げは `messages.paginationPageChangedUnknown`（既定「2 ページ目」）。

  | prop                                               | 内容                                                                                                                                                                    |
  | -------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | `page`                                             | 今のページ（1 始まり）。範囲の外の値は 1〜`pageCount` に丸めて表示する（利用側は呼ばない）                                                                              |
  | `pageCount?`                                       | ページの数。**0（行が無い）のときは「0 / 0」と表示し、前・次とも disabled**。省略すると総数なしの形（下の節）                                                           |
  | `hasNext?`                                         | `pageCount` が無いときだけ使う。`true` のときだけ「次へ」が有効。`pageCount` があれば無視する                                                                           |
  | `onPageChange(page)`                               | 前・次が押されたときに、移りたいページ（1〜`pageCount`）で呼ぶ。`page` を変えるのは利用側                                                                               |
  | `pageSize?` `pageSizeOptions?` `onPageSizeChange?` | 件数の選択。**`pageSize` と `pageSizeOptions` の両方があるときだけ出る**。選択肢に無い `pageSize` は選択肢に足す。選んだあとのページは利用側が決める（普通は 1 に戻す） |
  | `totalCount?`                                      | あれば「全 N 件」を出す                                                                                                                                                 |
  | `label?`                                           | `<nav>` の名前（既定は `messages.paginationLabel()` = 「ページ送り」）。1 画面に複数置くなら区別できる名前にする                                                        |
  | `messages?`                                        | 文言の差し替え（`UiMessages` の `pagination*`）。数の整形もここ（既定は 'ja' の桁区切り）                                                                               |

- **操作**: 前・次は普通の `<button>`（Tab で移り、Enter / Space で押す。独自のショートカットは無い）。端では
  `disabled`。フォーカスのあるボタンが disabled になったら、もう一方のボタンへフォーカスを移す。
- **読み上げ**: `page` が変わると、控えめな知らせ（`role="status"`）で `messages.paginationPageChanged`
  （既定「3 / 5 ページ」。総数なしは `paginationPageChangedUnknown`、既定「3 ページ目」）を読む。最初の表示と、`pageCount` だけが変わったときは読まない。
- **密度**: ボタンは `.banto-btn`、件数の選択も `--banto-control-height` に追従する（touch で 48px）。
  幅が足りないとき・文字を拡大したときは折り返す。
- `BantoGrid` との統合（grid がページ単位で表示する形）はまだ無い。今は上の例のように行を切って渡す。

## 参加のアプリの画面の部品（#1195 段 B5c）

利用者をほかのアプリ（発行元）と共有する「参加のアプリ」（ADR-0042）の画面に置く 3 つ。テンプレートの画面には
配線していない（テンプレートは参加のアプリではない）。`@banto/ui` はデータの形を持たないので、値は
`@banto/admin-core` の `authProvider.status()`・`login()`・`createIdentityLinkMonitor` から渡す。

```svelte
<script lang="ts">
	import { createIdentityLinkMonitor } from '@banto/admin-core';
	import { IdentityLinkBanner, UserManagementNotice, identityLoginText } from '@banto/ui';

	// ログイン済みのレイアウト: 帯。アンマウントで止める
	const link = createIdentityLinkMonitor({
		read: (options) => authProvider.identityLink(options),
		sessionChanged: (listener) => authProvider.onCredentialChanged(listener)
	});
	$effect(() => {
		link.start();
		return () => link.stop();
	});

	// ログイン画面: 今のエラーの表示に乗せる
	// error = identityLoginText(result.errorKind, messages) ?? result.error;
</script>

<IdentityLinkBanner status={link.status} verifiedAt={link.verifiedAt} {messages} />

<!-- 利用者の画面の代わり: status().userManagement があるときだけ -->
{#if userManagement}
	<UserManagementNotice management={userManagement} {messages} />
{/if}
```

- **`UserManagementNotice`**（`management: { name, url? }`・`onopen?`・`messages?`）: 「利用者は〈表示名〉で管理しています。」
  リンクは、資格を含まない `http(s)` の URL のときだけ出る（`safeManagementUrl`。新しいタブで開く）。`onopen(url)` を
  渡すと、クリックをそちらへ渡す（Tauri のアプリが自分の開き方で開く）。live region ではない。
- **`IdentityLoginNotice`**（`kind`・`messages?`）と **`identityLoginText(kind, messages?)`**: ログインの結果の
  `errorKind` が `identity_unreachable`（発行元に届かない＝しばらくして再試行）・`identity_unverified`
  （応答を確かめられない＝管理者に連絡）のときだけ文言を出す。ほかの失敗（パスワードの間違い・自前のアカウントの
  503）には何も出さない／`undefined` を返すので、ログイン画面の今までの表示がそのまま残る。部品は `role="alert"`。
- **`IdentityLinkBanner`**（`status`・`verifiedAt?`・`formatTime?`・`messages?`）: `status` が `unreachable`・
  `unverified` の間だけ帯を出し、最後に確かめた時刻を添える（`verified`・`null` は何も描かない）。**読み上げ**:
  帯そのものは live region ではない。見えない `role="status"` の領域が常にあり、`status` が**変わったときだけ**
  文言を入れる（つながらなくなった・確かめられなくなった・つながり直した）。同じ状態の読み直し・時刻の変化・
  `null`→`verified` は読まない。時刻は読み上げに入れない。
- 文言は `UiMessages` の `userManagement*`・`identityLogin*`・`identityLink*`（docs/conventions.md §13）。

見本は admin-template の `/ui-demo/joiner`（模擬のデータ。URL で開く）。

## LauncherBar（段階 5）

macOS のドックのようなアイコンのランチャー（[nav-launcher-plan.md](../../docs/design/nav-launcher-plan.md)、
ADR-0018 §11）。画面下に浮いたバーで、マウスを近づけたアイコンほど大きくなり、ホバーとキーボードの
フォーカスで名前のツールチップを出す。**表示と操作だけ**を持ち、ナビの定義・どの項目を出すか（権限）・
現在のページの判定（`active`）・バッジの件数・文言はすべて呼び出し側が渡す。リンクは素の `<a href>` なので、
SvelteKit のクライアント遷移は呼び出し側のアプリでそのまま効く（このパッケージは `$app/*` を知らない）。

| props       | 型                 | 既定       | 内容                                                                                                                                                                                                                                                             |
| ----------- | ------------------ | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `groups`    | `LauncherGroup[]`  | （必須）   | `{ id, ariaLabel, items }`。グループごとに `<nav aria-label>` を 1 つ描き、あいだに区切り線                                                                                                                                                                      |
| `position`  | `LauncherPosition` | `'bottom'` | `'bottom'`（下端の中央）・`'top'`（上端の中央。`--banto-shell-launcher-inset-top` だけ下げる。拡大は下向き、ツールチップは下）・`'left'` / `'right'`（その端の縦中央の縦向きのバー。拡大は縦の軸、ツールチップは本文側の横）。900px 以下はどれでも下端のタブバー |
| `magnify`   | `boolean`          | `true`     | 拡大する。`prefers-reduced-motion`・`(hover: none)`・900px 以下・マウス以外では自動で止まる                                                                                                                                                                      |
| `ariaLabel` | `string`           | なし       | バー全体の名前（付けると全体が `role="group"`）                                                                                                                                                                                                                  |

`LauncherItem` は `{ id, href, label, icon, active?, badge?: { text, label } }`。`label` がツールチップ・
狭い画面の小さなラベル・アクセシブルな名前（視覚的に隠した実テキスト。`badge.label` も名前に入る）になり、
`active` のリンクに `aria-current="page"` が付く。ツールチップは `aria-hidden` で、Esc はフォーカスの位置に
よらず閉じる（手前に `hasVisibleLayerAbove()` の層があるときは譲る。イベントは奪わない）。
900px 以下では画面下端いっぱいのタブバー（アイコン + 小さなラベル、拡大なし、最小 44×44px、
`env(safe-area-inset-bottom)`、入り切らなければ横スクロール）になる。

寸法・倍率・重なり順はトークン（`--banto-shell-launcher-*`・`--banto-z-launcher`、
[@banto/theme](../theme/README.md)）で、`@banto/theme/css` を読み込むこと（倍率のトークンが読めなければ
拡大しない）。バーは `position: fixed` なので、本文の下（上・左右に置くならその側）に
`--banto-shell-launcher-reserve` の余白を取るのは呼び出し側の仕事（900px 以下はどの位置でも下に
`--banto-shell-launcher-tabbar-reserve`）。上に置くときは、シェルのヘッダーの高さを
`--banto-shell-launcher-inset-top` に入れるとバーがヘッダーの下に来る（ヘッダーのメニューは
`popover` の最上位の層なのでバーより手前に出る）。拡大の曲線は純粋関数 `magnifyScale(distance, range, max)` として公開している。

```svelte
<script lang="ts">
	import { LauncherBar, type LauncherGroup } from '@banto/ui';
	import { House, Package, Users } from '@lucide/svelte';
	import { page } from '$app/state';

	const groups: LauncherGroup[] = $derived([
		{
			id: 'main',
			ariaLabel: '主要ナビゲーション',
			items: [
				{ id: 'home', href: '/', label: 'ホーム', icon: House, active: page.url.pathname === '/' },
				{
					id: 'items',
					href: '/items',
					label: '品目',
					icon: Package,
					active: page.url.pathname.startsWith('/items'),
					badge: { text: '3', label: '3 件の更新' }
				}
			]
		},
		// 権限で出し分けるのは呼び出し側（例: 管理者だけに渡す）
		{
			id: 'admin',
			ariaLabel: '管理ナビゲーション',
			items: [{ id: 'users', href: '/users', label: 'ユーザー', icon: Users }]
		}
	]);
</script>

<LauncherBar {groups} />
```

## シェルの狭い幅の状態（#850）

900px 以下でサイドバーをドロワーにするかを決める部品と状態（DOM・backdrop・フォーカスの移し替えは出さない。アプリが持つ）。
`.svelte.ts` を含むので `optimizeDeps.exclude` に `@banto/ui` を足す（トーストと同じ）。

| 名前                                                                         | 役割                                                                                                                            |
| ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| `NARROW_QUERY`・`narrowViewport`                                             | 900px 以下のメディアクエリと、それを読むリアクティブな状態（`narrowViewport.current`）。境は 900px 固定（CSS の `@media` と対） |
| `resolveShellNav(layout, isNarrow, menubarInsufficient, { narrowSidebar? })` | 純関数。`showBar`・`showSidebar`・`drawerMode`・`showDrawerButton` を返す                                                       |
| `createShellDrawer({ isDrawer })`                                            | ドロワーの開閉の状態。`open`・`toggle()`・`close()`。`isDrawer()`（getter）が偽に戻ったら閉じ、偽の間は開かない                 |

- `layout`: `'sidebar'`・`'launcher'`・`'menubar'`。launcher はサイドバーも ☰ も出さない。menubar は 900px より広ければバー、900px 以下か
  `menubarInsufficient`（バーが「その他」にまとめても入りきらない。HeaderNav の `onInsufficient`）の間はサイドバーがドロワー。バーは
  入りきらない間も隠して置いたままにし、幅が戻ったら測り直す（フラグを偽に戻す）とバーへ戻る。
- `narrowSidebar`: `'sidebar'` の狭い幅の扱い。`'drawer'`（既定。admin-template・banto-hub）はドロワー、`'column'`（ChronoGazer）は狭くても列のまま
  （ドロワーになるのは menubar の代わりのときだけ）。
- `createShellDrawer` は判断を持たない。`isDrawer` に `resolveShellNav(...).drawerMode` か自前の条件を渡す。遷移で閉じる・Esc・フォーカスはアプリ側。

```svelte
<script lang="ts">
	import { createShellDrawer, narrowViewport, resolveShellNav } from '@banto/ui';

	let menubarInsufficient = $state(false);
	const nav = $derived(resolveShellNav(navLayout, narrowViewport.current, menubarInsufficient));
	const drawer = createShellDrawer({ isDrawer: () => nav.drawerMode });
</script>
```

## HeaderNav（段階 6）

ナビのリンクをヘッダーの 1 行に並べる「メニューバー」（[nav-menubar-plan.md](../../docs/design/nav-menubar-plan.md)、
ADR-0018 §12）。上段は単独のリンク（素の `<a href>`）とグループの開閉ボタン（`<button aria-expanded aria-controls>`）で、
グループのリンクはクリック（タップ）したときだけドロップダウン（`popover="auto"`）に出す。幅に入りきらない項目は
右端から「その他 ▾」へ移し、その中ではグループを見出しで区切ってリンクを平らに並べる。**表示と操作だけ**を持ち、
ナビの定義・どの項目を出すか（権限）・現在のページの判定（`active`）・バッジの件数・文言はすべて呼び出し側が渡す。

| props            | 型                                | 既定         | 内容                                                                                                                                                           |
| ---------------- | --------------------------------- | ------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `entries`        | `HeaderNavEntry[]`                | （必須）     | `{ kind: 'link', ...HeaderNavLink }`・`{ kind: 'group', id, label, items: HeaderNavLink[] }`・`{ kind: 'menu', id, label, items: HeaderNavMenuItem[] }` の並び |
| `ariaLabel`      | `string`                          | （必須）     | `<nav>` の名前                                                                                                                                                 |
| `moreLabel`      | `string`                          | （必須）     | 「その他」のボタンの文言                                                                                                                                       |
| `updatesLabel`   | `(count: number) => string`       | 件数そのもの | `countLabel` の無い件数（未読）の読み上げ（リンクとボタンの名前に足す。例: 3 →「3 件の未確認の更新」）                                                         |
| `overflow`       | `boolean`                         | `true`       | `false` ではあふれを測らず「その他」も出さず、入れ物も伸ばさない（管理ナビの「管理 ▾」1 グループのように、いつも全部出すもの）                                 |
| `onInsufficient` | `(insufficient: boolean) => void` | なし         | 「その他」のボタンさえ入らなくなったとき `true`、戻ったとき `false`。シェルはこの間ドロワーに切り替える                                                        |

`HeaderNavLink` は `{ id, href, label, icon?, active?, count?, countLabel? }`。上段は文字だけで、`icon` はドロップダウンの中でだけ
描く。`active` のリンクに `aria-current="page"` が付き、それを持つグループ・「その他」のボタンには見た目のアクティブ
表示だけが付く（ボタンはページではないので `aria-current` は付けない）。`count` は**数値**で渡す: リンクは「99+」で
頭打ちのバッジ、グループ・「その他」のボタンは中の合計があれば点を出す。読み上げは、未読でない件数（「期限切れ 3 件」など）には
その項目の `countLabel` を渡す。無ければ `updatesLabel(件数)`。リンクの名前にはそのどちらかを足し、ボタンの名前には
`countLabel` の無いリンクの合計を `updatesLabel(合計)` で 1 つ（0 なら無し）と、`countLabel` のあるリンクの文を並び順に足す
（種類の違う数は足し合わせない）。`count` が 0 のリンクの `countLabel` は読まない。

**コマンドのメニュー**（`kind: 'menu'`、#663）: デスクトップのアプリの「表示」メニューのような、リンクではなく
操作を並べる項目。ボタンを押すと ui の `Menu`（`role="menu"`）が開き、`HeaderNavMenuItem` を `MenuItem` /
`MenuSeparator` で描く（リンクの開閉（disclosure）の中に ARIA の menu の役割を混ぜないため、別の部品にしている）。

- `HeaderNavMenuItem` は `{ kind: 'action', id, label, icon?, disabled?, danger?, title?, onSelect }`（選ぶと
  `onSelect` を呼んで閉じる）・`{ kind: 'checkbox', id, label, checked, disabled?, title?, onSelect }`
  （`role="menuitemcheckbox"`。選ぶと `onSelect` だけを呼び、開いたまま・フォーカスもそのまま）・
  `{ kind: 'separator', id }` のどれか。チェックの状態は呼び出し側が持ち、`onSelect` で切り替える（開いている
  間も新しい `checked` が出る）。
- キーボードとフォーカスは `Menu` と同じ（Enter / Space / 下の矢印で開いて先頭へ、上の矢印で末尾へ、Esc で閉じて
  ボタンへ戻る。`onSelect` がフォーカスをほかへ移したときは奪い返さない）。ボタンは上段の左右の矢印の移動に
  加わり、開いたメニューの中の左右の矢印はドロップダウンと同じく閉じて上段の隣へ移る。
- **「その他」へは移らない**（上段に固定）。あふれの計算では先にメニューの幅を取り、残りでリンクとグループを
  並べる（`fitCount` の `pinned`）。メニューと「その他」さえ入らないときは、ほかの項目と一緒に隠れて
  `onInsufficient(true)` になる（開いていたメニューは閉じる）。そのときドロワーに切り替えるシェルは、同じ操作を
  ドロワーの側にも用意する。

- **キーボード**（APG の disclosure navigation。`role="menubar"` / ロービング tabindex は使わない）: Tab で上段の
  全項目に止まる。上段では左右の矢印で隣へ（端で回り込む。「その他」も 1 項目）、Home / End で先頭 / 末尾へ。
  開閉ボタンで Enter / Space が開閉、下 / 上の矢印は開いて先頭 / 末尾のリンクへ。開いた一覧の中は上下の矢印・
  Home / End で移り（左右の矢印は一覧を閉じて上段の隣の項目へ移る。隣は開かない）、Tab で一覧の外へ出ると閉じ、Esc で閉じてボタンへ戻る。
- **あふれ**: 入れ物は `flex: 1 1 0; min-width: 0` で、ヘッダーの行が残した幅を取る。見えない測定用の行
  （`aria-hidden`・`inert`、`<span>` だけ）で全部の項目を測り、ResizeObserver・`entries` の変化・フォントの読み込みで
  測り直す（1 フレームにまとめ、個数が変わったときだけ書き換える）。個数の計算は純粋関数
  `fitCount(widths, available, moreWidth, gap, { previous?, pinned? })` として公開している（入りきらないときは
  `HEADER_NAV_INSUFFICIENT`（-1）。そこから戻るには `HEADER_NAV_RECOVER_SLACK` px の余裕が要る）。
- **寸法**はトークン `--banto-shell-menubar-*`（[@banto/theme](../theme/README.md)）。ドロップダウンは popover の
  最上位の層に出すので、glass のヘッダー（`backdrop-filter`）の中に置いても位置がずれない。

```svelte
<script lang="ts">
	import { HeaderNav, type HeaderNavEntry } from '@banto/ui';
	import { Factory, Gauge, House } from '@lucide/svelte';
	import { page } from '$app/state';

	const at = (href: string) => page.url.pathname === href;
	const entries: HeaderNavEntry[] = $derived([
		{ kind: 'link', id: 'home', href: '/', label: 'ホーム', icon: House, active: at('/') },
		{
			kind: 'group',
			id: 'plant',
			label: '工場',
			items: [
				{ id: 'lines', href: '/lines', label: 'ライン', icon: Factory, active: at('/lines') },
				{
					id: 'meters',
					href: '/meters',
					label: '計器',
					icon: Gauge,
					active: at('/meters'),
					count: 3
				}
			]
		}
	]);
</script>

<header class="app-header">
	<HeaderNav
		{entries}
		ariaLabel="主要ナビゲーション"
		moreLabel="その他"
		updatesLabel={(n) => `${n} 件の未確認の更新`}
	/>
	<!-- 管理ナビは別の <nav>。権限で出し分けるのは呼び出し側 -->
	<HeaderNav
		entries={adminEntries}
		ariaLabel="管理ナビゲーション"
		moreLabel="その他"
		overflow={false}
	/>
</header>
```

## ThreePaneLayout（#631）

左（ツリーなど対象の選択）・中央（タブなどの本体）・右（選んだ行の詳細）の 3 ペインの枠。中身はすべて
スニペットで受け、枠は中身に何も要求しない（context も型も渡さない。後で `@banto/dock-svelte` に同じ部品を
並べられるように）。中央の上の帯に、左右の開閉ボタンと選択中の対象名（`title` か `titleContent`）を出す。

- **広い幅**: 左右を帯のボタンで畳める（`leftCollapsed` / `rightCollapsed`、bindable）。境界は
  `role="separator"`（`aria-valuenow/min/max`・`aria-controls`）で、ドラッグか ←→（`resizeStep`、既定 16px）・
  Home（最小）・End（最大）で幅を変える。幅は `leftWidth` / `rightWidth`（px、bindable。保存はアプリの責務）。
  中央が `centerMinWidth` を割るときは右から順に左右を最小まで縮めて見せる（bind した幅は変えないので、
  広げれば戻る）。
- **狭い幅**: **枠自身の幅**（ビューポートではない。ResizeObserver）が `narrowBreakpoint`（既定 900）以下の
  とき、左右は中央に重なるドロワーになる（左は左端から、右は右端から、同時に 1 つ）。開いたドロワーは
  **モーダルのダイアログ**（#1055）: ペインは `role="dialog"`・`aria-modal="true"`（名前はペインの名前）になり、
  フォーカスが中へ移って閉じ込められ、**ペインの外はすべて `inert`**（枠の中央・帯だけでなく、枠の外のアプリの
  ヘッダーやサイドバーも。クリックも Tab も届かず、支援技術からも外れる。`trackModalLayer`）。ペインの上端の ✕・Esc・
  背景のクリック・アプリ（`leftDrawerOpen = false`、ツリーで選んだ後など）で閉じ、フォーカスは開いたときの要素
  （なければ帯のボタン）へ戻る。最初から開いた状態で始めたときも、フォーカスは中へ入る。背景（スクリム）が覆うのは
  枠の中だけ。広い幅へ戻るとドロワーの状態は閉じに戻る。いまの判定は `bind:narrow` で読める。
- 文言は `messages`（`threePaneLeft` / `threePaneRight` / `threePaneResizeLeft` / `threePaneResizeRight`、
  ドロワーの ✕ は `overlayClose`）。
- **外から扱う口**（#655。すべて任意で、渡さなければ上の挙動のまま）:
  - `onToggle(side, open)`: 帯のボタンで状態を変える**直前**に同期で呼ぶ。`open` は押した後の値（狭い幅はドロワーの開閉、広い幅は畳まれていない＝見える）。アプリ側の変更（`leftDrawerOpen = false` など）では呼ばない。`leftToggleEl` / `rightToggleEl`（bindable、読むだけの出力）は帯のボタン要素（無いときは `undefined`）で、フォーカスの戻し先などに使う。
  - `leftOpen` / `rightOpen`（既定 `true`、bindable）: `false` でそのペインと帯のボタンを出さない。**中身はアンマウントされる**（「閉じる」＝中身を捨てる）。中身を保つ「畳む」は従来の `leftCollapsed` / `rightCollapsed` で、`leftOpen` / `rightOpen` の切り替えでは変えない・戻さない。出さない間は、そのペインのドロワーの開閉状態も閉じに戻る。スニペットを渡さないペインは従来どおり出ない。**フォーカスがそのペインの中にあるときに `false` にすると、フォーカスは `body` に落ちる**（ペインも帯のボタンも消えるので戻し先が無い）。部品は戻し先を決めない。**戻し先はアプリが決める**（例: ペインのヘッダーの「閉じる」から閉じたら、アプリが一覧の選択行などへ `focus()` する）。
  - `leftDrawerModal` / `rightDrawerModal`（既定 `true`）: `false` で、狭い幅のそのドロワーを**非モーダル**にする。中央も枠の外も `inert` にならず（一覧やツリーを触れる）、背景（スクリム）も ✕ も出ず、`role="dialog"` にもならず（名前つきの `aside` のまま）、開いてもフォーカスを奪わない。Esc は、**フォーカスがドロワーの中にあるときだけ**閉じる（window では拾わない。中央のグリッドのセル編集や検索欄の Esc でドロワーまで閉じないため。モーダルのドロワーは従来どおり window でも拾う）。もう一方のドロワーとの排他（同時に 1 つ）・`data-esc-layer` は同じ。閉じるときにフォーカスがドロワー内にあれば帯のボタンへ戻す（開く前の要素は覚えない）。
  - スクリムには `data-three-pane-scrim` が付く（外から当ててよい属性として公開の約束。`role="presentation"` のまま。非モーダルのドロワーでは出ない）。
  - `narrowOverride`（`boolean`、未指定なら測った枠の幅と `narrowBreakpoint`）: 指定すると狭い／広いをそちらで決める（`bind:narrow` もこれに従う）。ビューポートの幅など、枠の幅以外に合わせたいときに使う。

```svelte
<ThreePaneLayout
	title={selected?.name}
	bind:leftWidth
	bind:leftDrawerOpen={treeOpen}
	messages={{ threePaneLeft: () => 'ツリー', threePaneRight: () => '詳細' }}
>
	{#snippet left()}<MyTree onselect={(n) => ((selected = n), (treeOpen = false))} />{/snippet}
	{#snippet right()}<RowDetail row={selectedRow} />{/snippet}
	<Tabs {tabs} bind:value={tab} label="表示">…</Tabs>
</ThreePaneLayout>
```

枠は `height: 100%` で親の高さに合わせる（親に高さを与える）。

## 使用例

```svelte
<script lang="ts">
	import { PageHeader, StatusBadge, SurfaceCard, LoadingState, EmptyState } from '@banto/ui';
</script>

<PageHeader title="商品" description="登録済みの商品の一覧です。">
	{#snippet actions()}
		<button type="button">新規作成</button>
	{/snippet}
</PageHeader>

<SurfaceCard title="状態">
	<StatusBadge variant="success" label="稼働中" />
</SurfaceCard>

<LoadingState label="商品を読み込み中…" />
<EmptyState title="商品がありません" />
```

```svelte
<script lang="ts">
	import { Menu, MenuGroup, MenuItem, MenuSeparator } from '@banto/ui';
</script>

<Menu label="ユーザーメニュー">
	{#snippet trigger(props)}
		<button {...props} type="button">メニュー</button>
	{/snippet}
	<MenuGroup label="アカウント">
		<MenuItem label="設定" onSelect={openSettings} />
	</MenuGroup>
	<MenuSeparator />
	<MenuItem label="ログアウト" danger onSelect={logout} />
</Menu>
```

`Menu` は項目が多くてトリガーの上下どちらにも収まらないとき、広い側の可用高（余白・枠線込み）に高さを抑えて中をスクロールする。メニュー自身のスクロール（ホイールや End・矢印で項目へ移ったときの自動スクロール）では閉じず、外側のスクロールでは従来どおり閉じる。

### 文脈メニュー（右クリック、#889）

`trigger` を省いた `Menu` は、`bind:this` で取った部品の `openAt({ x, y }, options?)` で画面の座標
（`clientX` / `clientY`）に開く。`BantoTree` の `onContextMenu`・`BantoGrid` の `onRowContextMenu` が
渡す座標をそのまま渡せばよい（キーボードの Shift+F10・Menu キーでは、両部品が行・セルの左下の座標を渡す）。

```svelte
<script lang="ts">
	import { Menu, MenuItem } from '@banto/ui';
	import { BantoGrid } from '@banto/grid-svelte';

	let rowMenu: ReturnType<typeof Menu> | undefined = $state();
	let target: Row | null = $state(null);
</script>

<BantoGrid
	{rows}
	{columns}
	getRowId={(row) => row.id}
	onRowContextMenu={(row, point) => {
		target = row;
		rowMenu?.openAt(point);
	}}
/>
<Menu bind:this={rowMenu} label="行の操作">
	<MenuItem label="編集" onSelect={() => edit(target)} />
	<MenuItem label="削除" danger onSelect={() => remove(target)} />
</Menu>
```

- 位置・キーボード・層はトリガーのメニューと同じ: 座標の右下に出し、下に収まらなければ上へ返し、
  左右は画面の内側に寄せる。↑↓（無効の項目を飛ばして端で回る）・Home・End・Esc、外側のクリックと
  外側のスクロールで閉じる。`role="menu"` の popover なので `closeOpenMenus`・`hasVisibleMenuLayer`・
  モーダルとの層の判定もそのまま効く。
- 閉じたときのフォーカスは、`openAt` を呼んだときにフォーカスを持っていた要素（木の行・表）へ戻す。
  その要素が閉じるまでに消えていれば（行の削除など）フォーカスを外す。`options.returnFocus` で
  戻り先を指定でき、`null` なら戻さない。戻しはメニューが隠れる前に行う（ブラウザーが popover を
  隠すときの「表示したときの要素へ戻す」より先に）。外側のクリックなどでフォーカスが既に外へ
  移っていれば触らない。Tab・Shift+Tab ではブラウザーの戻し（開いた元）に任せ、そこから通常の順に進む。項目から開いた `Modal` / `ConfirmDialog` は、閉じたあと戻り先へフォーカスを
  返す（トリガーのメニューも同じ）。
- マウスのボタンを押している間に呼ぶと（macOS・Linux では押した時点で `contextmenu` が来る）、
  離してから開く（離した操作の light dismiss で閉じないため）。押下が `pointerup` 以外で終わったとき
  （`pointercancel`・ウィンドウの切り替え・キー）は開かない。開いたまま呼ぶとその座標へ移る。
- 見本はテンプレートのユーザー管理（`/users`）の一覧の行の右クリックと、`/ui-demo` の Menu の欄
  （戻り先の 3 通り）。

```svelte
<script lang="ts">
	import { CommandPalette, type CommandPaletteItem } from '@banto/ui';

	let open = $state(false);
	const items: CommandPaletteItem[] = [
		{ id: 'nav.items', title: '商品', group: 'ナビゲーション', keywords: ['items'] },
		{ id: 'theme.dark', title: 'ダークテーマにする', group: 'テーマ', shortcut: 'Ctrl+D' }
	];
</script>

<button type="button" onclick={() => (open = true)}>コマンド</button>
<CommandPalette
	bind:open
	{items}
	onExecute={async (item) => {
		await runCommand(item.id);
	}}
/>
```

`LoadingState` の `label`（読み上げ文言）を省くとパッケージ既定の `defaultUiMessages.loading()`
（`'読み込み中…'`）になる。多言語化するアプリ（admin-template は Paraglide）は、
**既定に頼らず `label` を明示する**（英語表示で日本語が出ないように）。`CommandPalette` の
文言（`commandPaletteLabel`・`commandPalettePlaceholder`・`commandPaletteListLabel`・
`commandPaletteEmpty`・`commandPaletteRecent`）も同じで、既定は日本語。多言語化するアプリは
`messages` で渡す。

## アイコン

`icon` には `size` と `aria-hidden` を受ける Svelte 部品なら何でも渡せる（型は
`UiIconComponent`）。`@lucide/svelte` の部品はそのまま渡せる。このパッケージは lucide に
依存しない。**既定のアイコン**（Inbox・OctagonAlert・Circle・CircleCheck・TriangleAlert・
CircleAlert・Info の 7 つと、`Modal`・`Drawer` の × に使う X、`DateInput` の Calendar・ChevronLeft・ChevronRight・
ChevronsLeft・ChevronsRight、`TimeInput` の Clock、`ThreePaneLayout` の PanelLeft・PanelRight）は lucide の SVG を `src/icons/` に同梱した
もので、アイコン集としては公開しない。同梱アイコンは ISC（一部は Feather 由来の MIT）で、表記は各ファイルの先頭と
[src/icons/LICENSE](src/icons/LICENSE) にある。

## テーマ

スタイルは各部品のスコープ付き `<style>` に置き、`--banto-*` トークンだけを参照する。
消費側が `@banto/theme/css` を読み込むこと（無いとトークンが解決されず、色や寸法が
崩れる）。オーバーレイの背景と重なり順は `--banto-scrim`・`--banto-z-*` トークンを使う
（[@banto/theme](../theme/README.md)）。

```css
/* app.css 等 */
@import '@banto/theme/css';
```

## 依存

`dependencies`/`peerDependencies` は空。`svelte` も宣言しない（消費側の解決に任せる）。
`@banto/*` 間の import もゼロ（コアパッケージ、docs/conventions.md §4・§5）。

## 導入方法

npm レジストリには公開していない。モノレポ内では `workspace:*`、
外部リポジトリからは git サブディレクトリ依存で消費する。詳細は
[../../docs/publishing.md](../../docs/publishing.md) を参照。

## 見本

admin-template の `/ui-demo`（デモモードのときだけナビに出る）に各部品の主要な状態を
並べてある（メニュー・コマンドパレット・モーダル・ドロワーはボタンから開く）。

## 関連ドキュメント

- [ADR-0018: 汎用 UI 部品は新パッケージ `@banto/ui` へ段階的に切り出す](../../docs/adr/0018-shared-ui-package.md)
- 本体リポジトリ: https://github.com/tyaro/banto
