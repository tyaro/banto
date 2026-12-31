# @banto/forms

Banto のスキーマ駆動フォーム。定義オブジェクト（`FormSchema`）から
入力 UI・バリデーション・状態管理を自動生成する（spec §7）。text/
textarea/number/date/select/checkbox/password の各フィールド
コンポーネントを同梱する。

## 使用例

```svelte
<script lang="ts">
	import { BantoForm, createFormStore, type FormSchema } from '@banto/forms';

	const schema: FormSchema = {
		fields: [{ name: 'name', label: '商品名', type: 'text', required: true }]
	};
	const store = createFormStore(schema);

	async function handleSubmit(values: Record<string, unknown>) {
		console.log(values);
	}
</script>

<BantoForm {schema} {store} onSubmit={handleSubmit} />
```

## パスワード欄の表示・非表示（Issue #944）

`type: 'password'` の項目と、アプリが自前で置くパスワード欄には、入力欄の右端に目玉のボタンが付く。
押すたびに表示（`type="text"`）と非表示（`type="password"`）が入れ替わる（押している間だけではない）。
出さない指定は無い。既定は非表示で、フォームの送信・リセットと画面を離れたときに非表示へ戻る。
値とカーソル位置は切り替えても変わらない。`disabled` / `readonly` の欄ではボタンも無効。

ボタンの名前は `passwordMessages`（`BantoForm`）か `messages`（`PasswordInput`）で差し替える。
既定は「パスワードを表示」／「パスワードを隠す」。

```svelte
<script lang="ts">
	import { PasswordInput } from '@banto/forms';
	let password = $state('');
</script>

<!-- ラベルは入力を包まず、兄弟の <label for>（ボタンの名前が入力の名前に混ざらないように） -->
<div class="banto-field">
	<PasswordInput
		id="pw"
		class="banto-field-control"
		placeholder=" "
		bind:value={password}
		autocomplete="current-password"
	/>
	<label class="banto-field-label" for="pw">パスワード</label>
</div>
```

`class` は `<input>` に付く。省略すると `PasswordInput` が自分で枠を描く。タッチの盤との関係は
[touch-keys のレシピ](../../docs/recipes/touch-keys.md)。

## 下線型表示を選ぶ（v6.10.0、ADR-0024）

`BantoForm` に `appearance="underline"` を渡すと、対応版の `@banto/theme/css` の共有スタイルを使う。
forms と theme は同じ対応版へ更新し、アプリで theme CSS を読み込む。
省略または `appearance="default"` は従来の枠型表示。背景は両表示・直接利用とも既定で透明（ADR-0025）。
新しい依存・パッケージ間 import はない。

```svelte
<BantoForm {schema} {store} onSubmit={handleSubmit} appearance="underline" />
```

下線型では、すべての項目名を入力の上に固定して全文の高さを確保する。
text / password / number / select / date / textarea が対象で、checkbox はネイティブの形を使う。
checkbox の寸法は `--banto-checkbox-size`（既定・fallback とも `1.1rem`）で列表示メニューと揃える。
Space 操作・readonly の disabled fallback・送信対象の扱いは維持する（ADR-0026）。
placeholder・日付のネイティブ UI・textarea の4行と縦リサイズを維持し、浮動ラベルにはしない。
`FieldDef` や送信データ、検証・エラー関連付け、readonly / disabled の扱いは変わらない。
下線型の操作欄は折り返し、送信ボタンと直下の `.banto-btn` は文字に応じて高さが伸びる。

8種類の field は任意の `class` をネイティブ要素へ渡せる。checkbox を除く field で直接共通スタイルを使うときは、
実際の `label.banto-field.banto-field--stacked` 内に field（`class="banto-field-control"`）、
`span.banto-field-label` の順で置く。エラーは label 外へ描画し、ID・ARIA は呼び出し側で関連付ける。
`DraftNumberField` も class を受け取るが、`BantoForm` の number は従来の `NumberField` を使う。

## ラベル・エラー・読み取り専用（Issue #495）

`BantoForm` はフォームごとに入力とエラーの DOM ID を生成し、ラベルの `for` と
入力の `aria-describedby` を対応させる。同じスキーマを複数表示しても ID が重複しない。
エラーが消えると参照も外れる。`FieldDef.name` と store のキー・送信データは変わらない。
DOM の参照は項目名の `#id` ではなく、ラベルやフォーム内の要素から行う。

各 field 部品を直接使う場合、既定の ID は従来どおり `def.name`。任意の `id` と
`aria-describedby` も渡せる。補足・エラー要素の描画とその ID の一意性は呼び出し側が管理する。

- text / password / textarea / number / date と `DraftNumberField` の `def.readonly` は、
  ネイティブの readonly 属性を使う。フォーカス可能で、テキスト入力では値を選択できる。
- `disabled` は別の状態で、送信中などの操作を無効にするときに使う。
- select / checkbox はネイティブ readonly がないため、`def.readonly` でも従来どおり disabled にする。
- readonly / disabled の field は入力・変更・blur の callback を呼ばない。
  `DraftNumberField` は raw の更新・blur / Enter での確定・`onCommit` も行わない。
  編集途中から切り替えた場合も draft の値・未完成文字列・エラーを保つ。
- readonly 値は従来どおり検証・送信対象。store / draft の API による更新は可能で、
  UI の readonly は認可やデータの書き込み禁止を保証するものではない。

各 field のフォーカス枠は、通常のテーマの影に加えて透明な outline を持つ。
forced-colors で影が無効になってもシステム色の outline が残る。

## 検証で送信が止まったとき（Issue #1349）

`BantoForm` は、自前の検証で送信が止まったとき、または `onSubmit` の中の `store.setServerErrors` で
項目のエラーが返ったとき、次のように動きます（設定は要りません）。

- 画面の並び順で最初の不正な項目の、フォーカスできる要素へフォーカスを移し、見える位置へスクロールします
  （無効・非表示の要素は飛ばします）。サーバーの応答の場合、待っている間にフォーカスがフォームの外へ
  移っていれば動かしません。
- 読み取り専用でもフォーカスできる欄（テキストなど）にエラーがあれば、飛ばさずにそこへ移ります。エラーの文を
  読めるようにするためです。
- 不正な項目の件数を、polite の live region で読み上げます。
- 必須の入力には `aria-required="true"` が付きます（ネイティブの `required` は付けません）。
  `checkbox` には付きません。`required: true` でも未チェックは有効な値だからです。チェックを必須にする欄
  （同意など）は `validate` で断り、そのことを `label` か `help` に書いてください。
  `multiselect` と `file` は「入力必須」の説明をグループに付けます。
- エラーの文は、入力（グループの型は `fieldset`）の `aria-describedby` で結ばれます。`multiselect` と `file` は、
  先頭の選択肢と「ファイルを選択」のボタンにも同じ説明（入力必須・ヘルプ・エラー）が付きます。NVDA が `group` の
  説明を読まないためです。

読み上げる文は `formMessages`（`invalidCount(count)`・`requiredHint()`、既定は日本語）で差し替えます。
注入する日付・時刻の入力には `required` が渡るので、テキスト欄に `aria-required` を付けてください
（`@banto/ui` の `DateInput` / `TimeInput` / `DateTimeInput` は対応済み）。

## 未保存の変更の確認（issue #214）

保存型の画面では、`guardUnsavedChanges` をコンポーネントの初期化中に呼ぶと、
未保存のまま別の画面へ移ろうとしたときに確認を出す（再読み込み・タブを閉じる
ときはブラウザ標準の確認）。このパッケージは SvelteKit に依存しないため、
`beforeNavigate` は呼び出し側が渡す。

```svelte
<script lang="ts">
	import { beforeNavigate, goto } from '$app/navigation';
	import {
		BantoForm,
		UnsavedChangesNotice,
		createFormStore,
		guardUnsavedChanges
	} from '@banto/forms';

	const store = createFormStore(schema);
	let saving = $state(false);
	const guard = guardUnsavedChanges({
		isDirty: () => store.isDirty,
		isSaving: () => saving,
		beforeNavigate,
		message: () => '保存していない変更があります。変更を破棄して移動しますか？',
		isForced: (nav) => nav.to?.url.pathname === '/login'
	});

	async function handleSubmit(values: Record<string, unknown>) {
		saving = true;
		try {
			await save(values);
		} finally {
			saving = false; // 保存中のままだと、次の goto でも確認が出る
		}
		store.markClean(); // 移動の前に「保存済み」にする（確認を出さない）
		// 別の画面を選んだあと（遷移先の読み込み中も含む）は、自動で一覧へ戻らない
		if (guard.canAutoNavigate) await goto('/list');
	}
</script>

<BantoForm {schema} {store} onSubmit={handleSubmit}>
	<UnsavedChangesNotice pending={guard.pending} label="未保存の変更があります" />
</BantoForm>
```

「同じページ」の判定は既定でパス・クエリが同じ移動（hash だけの違いを含む）。
URL のクエリに画面の状態を持つページ（`?target=&tab=` を `goto` で書き換える
3 ペインの型など）は、`isSamePage: isSamePath` を渡すと、パスが同じならクエリが
違っても確認を出さない（コンポーネントは作り直されず下書きが残るため）。戻る・
進むにも効く。再読み込み・タブを閉じるは判定に関わらずブラウザ標準の確認。
自前の判定は `(from: URL, to: URL) => boolean` で渡せる。

確認は既定で `window.confirm`。アプリのダイアログで聞くには、`confirm` で `false` を返して移動をいったん止め、
ダイアログで聞き、同意されたら同じ移動をもう一度行って、そのときの `confirm` で `true` を返す（戻る・進むは
`history.go(navigation.delta)`、ほかは `goto`）。同意は次の 1 回の移動にだけ効かせる。実装は admin-template の
`src/lib/unsavedChanges.ts`。

同じ画面に複数のガードがあっても確認は 1 回。`hasUnsavedChanges()` はどれか
1 つでも未保存なら `true` を返すリアクティブな関数で、ルーターを通らない終了
（Tauri のウィンドウを閉じる等）の判定に使う。

## pane より長生きする draft と複数フォームの適用（issue #432）

ドックの pane は dock / undock で中身が作り直される。未適用の入力を残すには、
pane の外（ページや controller）で `createFormDraft` を作り、pane は mount のたびに
借りる。`DraftCoordinator` は複数のフォームの適用 / 破棄 / キャンセルを 1 回の確認で
まとめ、登録は `guardUnsavedChanges` の登録簿にもつながる（ルーターの離脱・
`hasUnsavedChanges()` が同じ draft を見る。確認は 1 つの navigation に 1 回のまま）。
設計は [shared-primitives-upstream-plan §3.5](../../docs/design/shared-primitives-upstream-plan.md)。

```svelte
<!-- ページ（pane より長生きする側） -->
<script lang="ts">
	import { beforeNavigate } from '$app/navigation';
	import {
		createDraftCoordinator,
		createFormDraft,
		draftSourceFrom,
		guardUnsavedChanges
	} from '@banto/forms';

	const coordinator = createDraftCoordinator({ message: () => m.unsaved_drafts() });
	const memo = createFormDraft({ key: 'memo', schema, initial: loaded });
	// FormDraft の登録は draft の寿命（ページ）に合わせる。pane の effect で登録すると、
	// keepMounted なしの hide / tab-switch で pane が消えた dirty な draft が pending でも
	// settle の対象でもなくなり、離脱時に未適用の入力を失う
	$effect(() => coordinator.register(draftSourceFrom(memo, (values) => save(values))));
	// ルーターの離脱でも確認するなら、画面のどこかで guard を mount しておく
	guardUnsavedChanges({
		isDirty: () => coordinator.pending,
		isSaving: () => coordinator.settling,
		beforeNavigate,
		message: () => m.unsaved_drafts()
	});

	// dock の lifecycle（@banto/dock-svelte 側）とのつなぎ方は遷移ごとに分ける:
	// - dock / undock / move-docked / reparent / tab-switch / hide: coordinator.capture([panelId]) して進める（確認しない）
	// - close: settle の結果が 'clean' / 'applied' / 'discarded' のときだけ閉じる
	async function canClose(panelId: string): Promise<boolean> {
		const result = await coordinator.settle([panelId], (dirtyKeys) =>
			askApplyDiscardCancel(dirtyKeys)
		);
		return result === 'clean' || result === 'applied' || result === 'discarded';
	}
</script>
```

```svelte
<!-- pane（mount のたびに作り直される側）: 欄を描くだけ。source の登録・解除はしない -->
<script lang="ts">
	import { DraftNumberField } from '@banto/forms';

	let { draft } = $props();
</script>

<DraftNumberField def={qtyField} {draft} />
```

- **適用**: `draftSourceFrom` の `apply` は、全欄を確定 → `snapshotForApply()` → 送信 →
  成功したときだけ `markApplied(snapshot)`。送る値は `snapshot.submitValues`（`visibleWhen` で隠れた欄のキーを除く）。baseline になるのは**適用を始めた時点の
  snapshot** で、適用の待機中に打った入力は dirty のまま残る。自前で書くときも同じ順で。
- **`settle` の結果**: `'applied'` / `'discarded'` は「解決した時点で対象がすべて clean」。
  待機中に入力があれば `'dirty-again'`、適用の失敗は `'failed'`、待機中に対象が
  入れ替わった（再登録・登録解除・同じ key の別の settle・dispose）ら `'stale'`。
  中身を捨ててよいのは `'clean'` / `'applied'` / `'discarded'` のときだけ。
- **登録の寿命**: `FormDraft` の source は**ページ（draft の寿命）で**登録し、pane の mount /
  unmount では消さない。非表示のままページを離れても pending で、`settle([key])` の対象になる。
- **自作フォーム**: pane と一緒に生きて消える状態を持つ `DraftSource`（`isDirty` / `apply` /
  `discard` と `capture` / `restore`）は pane の effect で `register` し、BantoForm にしなくてよい。`capture([key])` で
  取ったものは、同じ key の次の `register` で `restore` に渡る（rebind）。
- **数値欄**: `DraftNumberField` は `type="text"` + `inputmode="decimal"` で、`1e` のような
  未完成の文字列も draft に残す（確定は blur / Enter）。スピンボタンは無い。
  既存の `NumberField`（`type="number"`）は変わらない。
- 文言（`message`・検証の `messages.notANumber`）は解決済みの文字列で渡す。

## 日付の入力と注入（date-time-pickers PR-3）

`type: 'date'` の値は `YYYY-MM-DD`（実在の日）か、空なら **`null`**（`''` ではない。
[docs/design/date-time-pickers.md](../../docs/design/date-time-pickers.md) D6）。

- **検証**: `validateField` は正規の形でない値を `dateInvalid` にする。`min` / `max` は正規の文字列で、両端を含む
  （`min: '2026-11-02'`）。`isDateDisabled(date)` が `true` の日は `dateDisabled`。順は必須 → 形式 → 範囲 →
  無効日 → `validate`。`min` / `max` は型ごとに読み、型に合わない側の値（date の数値など）は無視する。
- **ピッカーの注入**: forms は `@banto/ui` を import しない（docs/conventions.md §4）。アプリが部品を渡す。

  ```svelte
  <!-- +layout.svelte: 下のすべての BantoForm / DraftDateField に効く -->
  <script lang="ts">
  	import { provideFieldInputs } from '@banto/forms';
  	import FormDateInput from '#lib/components/FormDateInput.svelte'; // DateInput + messages + locale

  	provideFieldInputs({ date: FormDateInput });
  </script>
  ```

  フォームごとに替えるときは `<BantoForm fieldInputs={{ date: OtherInput }} … />`（型ごとに context より優先）。
  渡される props は `DateFieldInputProps`（`@banto/ui` の `DateInput` の props の一部）。注入が無ければネイティブの
  `<input type="date">` のまま。

- **FormStore の経路**（`BantoForm`）: 打った文字列はそのまま値に入り、blur・Enter で部品が正規の形に直す。
  解析できない文字列は値のまま残って形式のエラーになる（古い日付が黙って送信されない）。検証（`touch`）は
  フォーカスが部品全体（入力欄・ボタン・カレンダー）から出たときだけ走る。
- **FormDraft の経路**（`DraftDateField`）: 打った文字列は `draft.raw` に入り、`commit` が寛容な形（`2026/11/7`・
  全角・`11/7` は今年）を `YYYY-MM-DD` に直して検証する。カレンダーで選んだ日はすぐに確定する。
  打った文字の確定は blur・Enter。コードが出す `change`（タッチの盤の確定）でも確定し、その後の blur・Enter で
  `onCommit` は重ねて呼ばれない（利用者の操作による `change` は使わない。ブラウザー標準の日付の入力欄は打っている
  途中にも出すため、#1310）。
- `appearance="underline"` のフォームでも、注入した部品は自分の枠のまま（下線にならない）。ラベルは上に並ぶ。

## 時刻・日時の型（date-time-pickers PR-5）

`type: 'time'` の値は `HH:mm`（00:00〜23:59）、`type: 'datetime'` は `YYYY-MM-DDTHH:mm`（タイムゾーンを持たない
壁時計の時刻、[設計書](../../docs/design/date-time-pickers.md) D4）。空は date と同じく `null`。

- **検証**: 形式 → `min` / `max`（正規の文字列、両端を含む）→（datetime のみ）`isDateDisabled`（値の日で判定）→
  `step`（分。0:00 からの刻みに合うか。省略・正でない整数なら検査しない）。文言は `ValidationMessages` の任意の
  `timeInvalid` / `timeMin` / `timeMax` / `timeStep` / `dateTimeInvalid` / `dateTimeMin` / `dateTimeMax`
  （datetime の `min` / `max` は空白区切りで文言に渡す）。Rust の `banto_core::datetime` が同じ規則・同じ既定の文言。
- **ピッカーの注入**: `provideFieldInputs({ date, time, datetime })`。渡される props は `TimeFieldInputProps` /
  `DateTimeFieldInputProps`（`@banto/ui` の `TimeInput` / `DateTimeInput` の props の一部。`step` も渡る）。注入が無ければ
  ネイティブの `<input type="time">` / `<input type="datetime-local">`（`step` は秒に直して渡す）。
- **経路**: `BantoForm`（FormStore）も `DraftDateField`（FormDraft。`def.type` に合う部品を使う）も date と同じ流れ。
  `FormDraft.commit` は `930` → `09:30`、`2026/11/7 9:30` → `2026-11-07T09:30` に直す。秒付き・`24:00`・日付だけの
  datetime は形式のエラー。datetime の入力欄は空白区切り（`2026-11-07 09:30`）で見せる。

## 配置: セクション・列・表示条件・ヘルプ文（Issue #714）

すべて省略可能で、今の 1 列の定義はそのまま動く。`fields` は平らな配列のままで、
セクションは欄の `section`（セクションの `id`）で結ぶ。

```ts
const schema: FormSchema = {
	columns: 2, // 既定の列数（1〜3）。セクションの `columns` が優先
	sections: [
		{ id: 'basic', title: '基本情報', description: '必須の項目を先に置く。' },
		{ id: 'ship', title: '配送', columns: 1 }
	],
	fields: [
		{
			name: 'name',
			label: '名称',
			type: 'text',
			required: true,
			section: 'basic',
			help: '40 文字まで。'
		},
		{ name: 'memo', label: 'メモ', type: 'textarea', section: 'basic', fullWidth: true },
		{ name: 'gift', label: 'ギフト包装', type: 'checkbox', section: 'ship' },
		{
			name: 'wrap',
			label: '包装メッセージ',
			type: 'text',
			required: true,
			section: 'ship',
			visibleWhen: (values) => values.gift === true
		}
	]
};
```

- **見出し**: セクションは `fieldset` + `legend` で、`description` は `aria-describedby` で結ぶ。描画の順は「セクションを持たない欄 →
  `sections` の順」。`section` が知らない id の欄はセクション無し扱い。表示する欄が無いセクションは見出しごと消える。
- **列**: フォーム自身の幅に対する container query（ドロワーの中でも効く）。36rem 未満は 1 列、36rem 以上で 2 列、54rem 以上で
  3 列。`fullWidth: true` の欄は 1 行を使う。DOM の順がそのまま読み上げとタブの順なので、列の都合で欄を並べ替えない。
- **`visibleWhen(values)`**: false の間、欄は描画されず、検証（`required` を含む）にも送信の値にも入らない。
  `onSubmit` には `store.submitValues`（隠れた欄のキーだけを除いた値。欄に無いキーは残る）が渡る。
  入力した値は消さずに `store.values` に残るので、再び表示されれば戻る（`isDirty` は値全体で見るため、隠した後も変更ありのまま）。
  更新で隠れたキーが「送られなかった」ことをサーバーがどう扱うか（無視か、空にするか）は `DataProvider` 側で確かめる。
  draft も同じで、`draftSourceFrom` の `apply` に渡る値（`snapshotForApply().submitValues`）は隠れた欄のキーを除く。
  `values`・`raw`・baseline（dirty の比較）は全体のまま。
  フォーカスのある欄が隠れたときは、画面の表示順（セクションを含む）で直前の見える欄、無ければ後ろの欄へ移す。
  disabled などでフォーカスできない欄は飛ばし、どれも無ければ送信ボタンへ移す（`focusCandidateNames`）。
- **`help`**: 欄の下に出し、入力欄が `aria-describedby` で指す。エラーも出ているときは「ヘルプ → エラー」の順で両方を指す。

純関数（`isFieldVisible`・`submitValuesOf`・`layoutOf` など）は `layout.ts` にあり、Svelte なしで使える。

## 選択肢の型と単位つきの数値（Issue #714）

```ts
const options = [
	{ value: 'normal', label: '通常' },
	{ value: 'express', label: 'お急ぎ' }
];
const schema: FormSchema = {
	fields: [
		{ name: 'speed', label: '配送方法', type: 'radio', options, default: 'normal' },
		{ name: 'size', label: 'サイズ', type: 'radio', variant: 'segmented', options: sizes },
		{ name: 'extras', label: '同梱物', type: 'multiselect', options: extras, required: true },
		{ name: 'weight', label: '重量', type: 'number', suffix: 'kg' },
		{ name: 'price', label: '価格', type: 'number', prefix: '¥' }
	]
};
```

- **`radio`**: `options` から作る単一選択。値は select と同じ（未選択は `''`、`options` に無い値を弾かないのも同じ）。
  `fieldset`（`role="radiogroup"`）+ `legend`（欄の label）の中にネイティブの radio を並べるので、矢印キーの移動はブラウザに任せる。
  `required` は未選択をエラーにする。
- **`variant: 'segmented'`**: 同じ radio をボタンの並びとして描く（型は増やさない）。入力は不可視のまま各ボタンに重なり、
  フォーカス・矢印キー・読み上げの名前（「L、ラジオボタン」）はそのまま。選んだ区画は塗りに加えて太字とチェックの印でも示す。
- **`multiselect`**: checkbox の群（`fieldset` + `legend`）。値は `options` の順の配列で、空は `[]`。
  `required` は「1 つ以上」。combobox 型の複数選択は無い。
  選択肢の値は型つき（`===`）で比べるので `1` と `'1'` は別の選択肢。文字列だけを受ける経路（draft の raw など）では表記が同じ型違いを区別できず、`options` の最初に一致したものを使う。
- **単位 `prefix` / `suffix`（number のみ）**: 入力の前後に文字を出すだけで、値は数値のまま。桁区切りなどの書式は付けない。
  文字は `aria-hidden` にして label の名前に混ぜず、入力欄の `aria-describedby` に「単位 → ヘルプ → エラー」の順で足す。
  `DraftNumberField` でも同じ。
- **群の型と `BantoForm`**: 群の型は自分で `fieldset` + `legend` を描くので、`BantoForm` は label を足さない
  （`appearance="underline"` でも枠型の見た目）。欄の `id`（`visibleWhen` で隠れたときのフォーカスの退避先）は最初の入力に付き、
  `aria-describedby`（ヘルプ・エラー）と、radio の `aria-invalid` は fieldset に付く。単体の `RadioField` / `MultiselectField` も同じ props。
- **grid**: `columnsFromSchema` は radio を select と同じに（ラベル表示・select のセルエディタ）、multiselect を表示専用（ラベルを「、」でつなぐ）にする。
- **消費側の注意**: `FieldType` の union が広がるので、網羅 switch をしている利用側は型エラーになる。

## 参照選択（Issue #714）

ほかのリソースのレコードを、検索して選ぶ欄（combobox）。**値は id だけ**で、表示名は欄が持つ。
forms はデータの契約を持たず、候補と表示名は欄の定義に渡す 2 つの関数から得る。

```ts
import type { FormSchema, ReferenceOption } from '@banto/forms';

const schema: FormSchema = {
	fields: [
		{
			name: 'ownerId',
			label: '担当者',
			type: 'reference',
			required: true,
			// 打った文字の候補。query が '' のとき（↓ で開いたとき）は、最初の数件を返す。
			search: async (query, signal): Promise<ReferenceOption[]> => {
				const res = await fetch(`/api/users?search=${encodeURIComponent(query)}`, { signal });
				const users: { id: number; name: string; dept: string }[] = await res.json();
				return users.map((u) => ({ value: u.id, label: u.name, description: u.dept }));
			},
			// 保存された値（id）の表示名。レコードが無ければ null。
			resolve: async (value, signal) => {
				const res = await fetch(`/api/users/${value}`, { signal });
				if (res.status === 404) return null;
				const u = await res.json();
				return { value: u.id, label: u.name };
			}
		}
	]
};
```

テンプレート（admin-template）には、`DataProvider` からこの 2 つを作る補助 `referenceFrom` がある
（`src/lib/banto/reference.ts`。`search` は `getList` のクイック検索、`resolve` は `getOne`）。

```ts
import { getDataProvider } from '@banto/admin-core';
import { referenceFrom } from '#lib/banto/reference.js';

{ name: 'ownerId', label: '担当者', type: 'reference',
  ...referenceFrom(getDataProvider, 'users', { labelOf: (u: User) => u.name, descriptionOf: (u) => u.dept }) }
```

- **値**: `ReferenceOption.value`（`string | number`）がそのまま入る（`2` と `'2'` は別のもの）。未選択は `null`。
  `referenceFrom` の `idOf`（既定は `id`）は、`provider.getOne` がそのまま引けるキーに限る（`resolve` が保存値をそのまま `getOne` に渡すため。`s-${id}` のように作った値は再表示で引けない）。
  `required` は「値があること」（`0` は値）。
- **値が変わるのは 2 つのときだけ**: 候補から選んだとき（Enter・クリック）と、入力を消して欄を出たとき（`null` になる）。
  打った文字だけでは値は変わらない。選ばずに欄を出ると、入力は今の値の表示名に戻る。
- **表示名**: 初期値や外から変わった値は `resolve` で引く。引けるまでと、引けないとき（`null`・失敗）は、値をそのまま出す。
  選んだ直後は候補の `label` を使い、`resolve` は呼ばない。
- **検索の語が変わったら**: 前の語の候補は消え（「検索中」）、新しい応答が来るまで ↓・Enter・クリックで選べない。IME の変換中も、前の検索の応答は出さない。
- **キー操作**（WAI-ARIA APG の combobox + listbox、リストの自動補完）: 打つと開く。↓（Alt+↓）で開く、↑↓ で候補を移る（端で止まる）、
  Enter で決める、Alt+↑ で閉じる。**Esc は開いた一覧を閉じ（打った文字は残る）、もう一度押すと入力を今の値の表示名に戻す**。
  Tab は決めずに出る。一覧が開いている間の Enter はフォームを送信しない。閉じているときの Enter は、入力を確定（消してあれば `null`）してから送信に進む。
  打っただけでは候補はアクティブにならない（↑↓ かポインタで移る）。
- **a11y**: 入力欄が `role="combobox"`（`aria-autocomplete="list"`・`aria-expanded`・`aria-controls`・`aria-activedescendant`）で、
  フォーカスは入力欄に残る。候補は `role="option"`（アクティブなものが `aria-selected="true"`）。一覧の中は何もフォーカスを取らないので、
  ポインタで押しても入力欄は blur せず、クリックで選べる。listbox は候補があるときだけ置く（`aria-expanded` もそのときだけ `true`）。
  検索中・0 件・失敗のときは、同じ枠に文だけを出す。
- **非同期**: 入力は `REFERENCE_SEARCH_DEBOUNCE_MS`（250ms）だけ待ってから検索する（単体の `ReferenceField` は `debounceMs` で変えられる）。
  新しい入力・閉じる・欄の破棄で、前の検索の `signal` を abort する。`search` が `signal` を見なくても、古い応答は捨てる（新しい応答を上書きしない）。
  IME の変換中は検索せず、確定したときに検索する。
- **状態の表示と読み上げ**: 検索中・0 件・失敗は一覧の中に出し、同じ文を `role="status"`（`aria-live="polite"`）で読み上げる。候補が届くと件数を読み上げる。
  文言は `BantoForm` の `referenceMessages`（単体では `messages`）で差し替える。型は `ReferenceFieldMessages`
  （`loading`・`noResults(query)`・`resultCount(count)`・`searchFailed(error)`・`listLabel(def)`）。`searchFailed` は reject の値を受け取るので、原因ごとに文を変えられる。
- **一覧の位置**: `popover="manual"` で最前面に出すので、ドロワーやスクロールする枠に切られない。入力欄と同じ幅で下に出し、下に入らず上のほうが広ければ上に出す。
  スクロールやリサイズでは入力欄に付いて動く。高さは `--banto-reference-list-max-height`（既定 `16em`）まで。
  開いている間は `data-esc-layer` を持ち、Esc を消費するので、外側のドロワーやモーダルは閉じない。
- **`appearance="underline"`**: 入力欄は下線の見た目になる。label は入力欄を包まず、隣に置く（日付の注入と同じ。一覧の文字が名前に混ざらないようにするため）。
- **draft**: `FormDraft` は参照の raw の文字を値として解釈しない（空白だけなら `null`、それ以外は値を変えない）。値は `setValue` で入れる。
  draft 用の欄のコンポーネントは無い。
- **grid**: `columnsFromSchema` は参照の型を表示専用にし、値（id）をそのまま出す（`resolve` は非同期なので、セルの `format` からは呼べない）。
  名前を出すときは、行やアプリがすでに持っている名前を `overrides[name].format` で渡す。
- **消費側の注意**: `FieldType` の union に `'reference'` が増えるので、網羅 switch をしている利用側は型エラーになる。

## 連動する選択肢（Issue #1353）

ほかの欄の値で選択肢を変える（大分類 → 小分類）。

```ts
const subcategories = [
	{ category: 'tool', value: 11, label: 'レンチ' },
	{ category: 'part', value: 21, label: 'ねじ' }
];
const schema: FormSchema = {
	fields: [
		{ name: 'category', label: '大分類', type: 'select', options: categories },
		{
			name: 'subcategory',
			label: '小分類',
			type: 'select',
			dependsOn: ['category'],
			options: subcategories, // 全件。一覧で名前を出すのに使う
			optionsFor: (values) => subcategories.filter((s) => s.category === values.category)
		},
		{
			name: 'contactId',
			label: '担当者',
			type: 'reference',
			dependsOn: ['category'],
			// 3 つ目の引数は、フォームの今の値。
			search: (query, signal, values) => searchContacts(query, values?.category, signal),
			resolve: resolveContact
		}
	]
};
```

- **`optionsFor`**（select / radio / multiselect）: 画面の選択肢は、あればこれになる。`options` は全件として残す。
- **`dependsOn`**: この欄が連動する欄の名前。無い名前と循環（自分自身を含む）は、定義した時点で例外。`file` 欄には付けられない。
- **親が変わったとき**（`FormStore.setValue` で値が実際に変わったとき）: 子の値が新しい選択肢（`optionsFor`、無ければ `options`）に
  あれば残し、無ければ空にする（select・radio は `''`、multiselect は合うものだけ残す、reference は `null`、ほかの型は初期状態の空）。
  値は型も含めて比べる。選択肢が数値の `2` で、保存された値が文字列の `'2'` だと、画面では選ばれて見えていても、親を変えたときに空になる。
  孫にも順に効く。隠れている欄と `readonly` の欄も同じ。空にした欄のエラーは消える（`touched` は付けず、検証もしない）。
- **開いただけでは変えない**: 初期値、`reset`、`markClean` では子の値を変えない。保存された値が今の選択肢に無くても、消さずエラーにもしない。
- **`store.values = …` の直接代入では動かない**（競合の解消などで、そのまま入れるため）。
- **参照の候補**: 親が変わると、前の親で出した候補は消え、今の値で検索し直す。テンプレートの `referenceFrom` は、
  `filters` に `(values) => FilterState[]` を渡せる。
- **単体の欄の部品**: `SelectField` などは `options` だけを読む。`def={{ ...def, options: optionsOf(def, values) }}` を渡し、
  `ReferenceField` には `values` を渡す（値の消し直しは `FormStore` の役目）。
- **`FormDraft` は対象外**: `dependsOn` か `optionsFor` を持つスキーマは例外になる。
- **一覧**: `columnsFromSchema` は、`dependsOn` を持つ欄とその親を、セル編集できなくする（`overrides` の `editable: true` で戻せる）。
  名前の表示は `options` を使う。
- **CSV 取り込みでは働かない**: 列の値はそのまま送られる。
- **組み合わせの正しさはサーバーで検証する**。画面の選択肢は入力の手助けで、保証ではない。

## 自動計算（Issue #1353）

ほかの欄の値から値を作る（数量 × 単価 → 金額）。

```ts
const schema: FormSchema = {
	fields: [
		{ name: 'quantity', label: '数量', type: 'number' },
		{ name: 'unitPrice', label: '単価', type: 'number' },
		{
			// 計算項目: readonly あり
			name: 'amount',
			label: '金額',
			type: 'number',
			readonly: true,
			dependsOn: ['quantity', 'unitPrice'],
			compute: ({ quantity, unitPrice }) =>
				typeof quantity === 'number' && typeof unitPrice === 'number'
					? Math.round(quantity * unitPrice)
					: undefined
		},
		{
			// 提案: readonly なし。手で直せる
			name: 'shippingFee',
			label: '送料',
			type: 'number',
			dependsOn: ['amount'],
			compute: ({ amount }) =>
				typeof amount === 'number' ? (amount >= 10000 ? 0 : 500) : undefined
		}
	]
};
```

- **計算項目と提案**: `compute` のある欄が `readonly: true` なら計算項目、無ければ提案。提案は手で直せるが、
  親が変わると、直した後でも計算値で上書きする。
- **いつ計算するか**: `FormStore.setValue` で親（`dependsOn`）の値が実際に変わったとき。計算の結果を親にする欄や、
  連動する子にも順に効く。隠れている欄も計算する（送信には含めない）。変わった欄のエラーは消える。
- **開いたとき**: コンストラクタと `reset` では、渡した値にキーが無い欄だけ計算する（`default` より優先）。
  キーがある欄はそのまま。新しい入力欄を開いただけでは、未保存にならない。
- **計算しないとき**: `store.values = …` の直接代入と `markClean`。
- **`compute` の書き方**: 同期で、副作用を持たず、例外を投げない。丸めは `compute` の中で行う。
  `dependsOn` が無いと、定義した時点で例外。`file` 欄には付けられない。
- **空の扱い**: `undefined`・`NaN`・無限大を返すと、その型の空になる（number は `''`）。select・radio・multiselect では、
  選択肢に無い値も空になる。空の number 欄の値は `''` なので、上の例のように型を確かめてから計算する。
- **保存の競合**: `recalculated(schema, values, saved)` は、計算項目だけを見て、親の値が `saved` と同じなら
  `saved` の値を使い、違えば計算し直した新しいオブジェクトを返す。提案は変えない。`values` には、
  サーバーに残る値を渡す（送らない隠れた欄は `saved` の値）。テンプレートの詳細画面は
  これを使い、計算項目は競合のダイアログに出さない。
- **対象外**: `FormDraft` は `compute` を持つスキーマで例外になる。CSV 取り込みでは計算しない
  （計算項目は `readonly` なので取り込み対象外、提案は CSV の値のまま）。
- **正しい値はサーバーで計算・検証する**。画面の計算は入力の手助けで、保証ではない。

## ファイル型（Issue #714、計画 §4.12）

`type: 'file'` は、レコードに付くファイルの欄。**ファイルはレコードの列ではなく、添付の既存の仕組み**
（親の `resource`・`resourceId` に付く別の行）のまま扱う。forms は通信の契約を持たず（参照選択の `search` と同じ流儀）、
フィールド定義の `file.client` に渡された口だけを通す。`@banto/attachments` は import しない。

```ts
import { attachmentsClient } from '#lib/banto/attachmentsClient.js'; // アプリの添付クライアント

const schema: FormSchema = {
	fields: [
		{ name: 'name', label: '名前', type: 'text', required: true },
		{
			name: 'files',
			label: '資料',
			type: 'file',
			file: {
				client: attachmentsClient, // list / upload / remove（AttachmentsClient の部分。そのまま渡せる）
				resource: 'items',
				accept: '.pdf,image/*', // 画面だけの確認
				maxFileSize: 5 * 1024 * 1024, // 同上（バイト）
				maxFiles: 3 // 同上（既にあるもの + 選んだもの）
			}
		}
	]
};
```

```svelte
<!-- 編集: fileParentId にレコードの id。新規: 渡さない（null） -->
<BantoForm {schema} {store} fileParentId={item?.id ?? null} onSubmit={save} />
```

- **編集（`fileParentId` あり）**: 一覧を出し、選んだらすぐアップロード、削除もすぐ（`file.confirmRemove` で確認。既定は
  `window.confirm`）。`AttachmentsPanel` と同じ振る舞いで、サーバーの口は既存の添付のルート・コマンドだけ。
- **新規（`fileParentId` なし）**: 選んだファイルは欄の値の中で保留する。**レコードの作成が成功した後で**、返ってきた id に
  `uploadPendingFiles` で順にアップロードする（先に上げて後で結び付ける形は採らない）。

  ```ts
  import { uploadPendingFiles } from '@banto/forms';

  async function save(values: Record<string, unknown>) {
  	const created = await provider.create('items', values); // values にファイルは入っていない
  	store.markClean();
  	const { failed } = await uploadPendingFiles(schema, store, created.id);
  	// failed が空でなくてもレコードは残る。失敗したファイルは欄に理由つきで残るので、
  	// fileParentId に created.id を渡して編集の状態にすれば「再試行」できる。
  }
  ```

  `uploadPendingFiles` は reject しない。成功したものは `existing` へ移り、断られたものは `pending` に `error` つきで残る
  （黙って捨てない）。`store` を作り直して編集画面へ移るなら、`failed` を `initial` に
  `{ files: { existing: null, pending: failed } }` として渡せば引き継げる。
  テンプレートの配線の実例は `apps/admin-template` の `lib/resource/ResourceDetail.svelte`（作成のあとに上げ、失敗は
  `pendingUploads.ts` で編集画面へ引き継ぐ）と `lib/banto/resources/items.ts`（欄の定義）。
  `ResourceDetail` に載せる `file` 欄のクライアントは `uploadWhile` を持つこと（送る直前にセッションを確かめる契約。
  `lib/resource/sessionUpload.ts`）。持たないクライアントの送信は拒否される。

- **進捗**: 1 件の送信が 500ms を超えると、その行に出る（欄の送信も `uploadPendingFiles` も。続けて送るときは、一度出たら次のファイルからは待たずに出す）。量は `client.upload` の第 4 引数 `onProgress(sentBytes, totalBytes)` で渡す（任意。呼ばないと量の無い動く棒になる。`sentBytes >= totalBytes` は「処理中…」）。
- **値**: `FileFieldValue` = `{ existing: FileFieldMeta[] | null, pending: PendingFile[] }`。`existing` は口の `list` が返したもの
  （`null` は「まだ分からない」。一覧が届く前・取得の失敗）。
- **送信値に入らない**: `store.submitValues`（`onSubmit` に渡る値）と `submitValuesOf` は `file` 型のキーを除く。
  レコードの API は `File` もファイルの中身も受けない。
- **未保存**: 見えている欄に保留（`pending`）がある間は `store.isDirty` が真。`markClean()` では消えない
  （アップロードされるか、取り消されるまで）。`existing` の増減は dirty にしない。
- **`visibleWhen`**: 隠れている欄は検証されず、dirty にも数えず、`uploadPendingFiles` も何も送らない（値は残る）。
- **送信の途中で隠れた・`disabled`／`readonly` になったとき**: まだ送っていないファイルは送らず、選んだまま残す。すでに `client.upload` を呼んだ 1 件は止めず、元のレコードに届くことがある。
- **1 つのフォームに 1 欄まで**: 添付は親のレコードに付き、欄を区別できない。2 欄目は `createFormStore` が例外を投げる
  （`file.client`・`file.resource` の無い `file` 欄も同じ）。確かめるだけなら `assertFormSchema(schema)`。
- **`FormDraft` では使えない**: `createFormDraft` は `file` 欄のある schema で例外を投げる（draft は値を複製して pane より
  長く持つので、`File` を持たせない）。
- 文言は `BantoForm` の `fileMessages`（単体の `FileField` では `messages`）と、検証の `ValidationMessages` の
  `fileTooLarge`・`fileTypeNotAccepted`・`fileTooMany`。口が reject したら、その `message` をそのまま出す
  （demo モードの拒否、サーバーの上限など）。
- `columnsFromSchema`（`@banto/grid-svelte`）は `file` 欄を列にしない。

### ドロップと貼り付け

欄へのドロップと、欄の中にフォーカスがあるときの画像の貼り付けでもファイルを追加できる（ボタンで選ぶのと同じ検査を通る。
`fileParentId` があればすぐ送る）。`disabled`・`readonly`・送信中・一覧の読み込み中・`maxFiles` に達した欄は受け付けない。
フォルダは追加せず、理由を出す。欄の外に落としたファイルをブラウザが開かないようにすることと、Tauri の窓の
`dragDropEnabled: false` はアプリの側（`@banto/attachments` の README と同じ）。

### 画面の検証は「入力の手助け」で、保証ではない

添付の API は `resource`・`resourceId` の単位で、どの欄のファイルかを知らない。そこで分かれる:

- **欄の制約**（`required`・`maxFiles`・`accept`・`maxFileSize`）は**画面だけ**が見る。サーバーは強制しない。
  **業務上の必須は保証しない**: 別のクライアントから作ったレコードや、新規で作成の後のアップロードが失敗した場合に、
  「必須」の添付が無いレコードができる。保証したいアプリは、自分のドメインのサーバーの契約
  （例: 状態を進める操作の handler が添付の数を確かめる）に置く。
- **共通の安全の上限**（1 ファイルの大きさ、マジックバイトでの MIME の判定、認可、親の実在）は**サーバー**が今のまま強制する。
  画面の制約がこれより緩くても、サーバーの拒否がそのまま表示される。`accept` はブラウザが申告した種類と名前で見るだけ。

- **消費側の注意**: `FieldType` の union に `'file'` が増えるので、網羅 switch をしている利用側は型エラーになる。

## 欄と保存ボタンの間に差し込む（`beforeFooter`、Issue #1360）

スキーマに欄の無い部分（明細行の表など）を、欄と保存ボタンの行の間に描く snippet です。`children` は保存ボタンの
行の中（削除ボタンなど）、`beforeFooter` はその行の上です。

```svelte
<BantoForm {schema} {store} onSubmit={save}>
	{#snippet beforeFooter({ disabled })}
		<LinesTable
			value={store.values.lines}
			{disabled}
			onChange={(lines) => store.setValue('lines', lines)}
		/>
	{/snippet}
</BantoForm>
```

- 渡る引数は `disabled` だけ（欄に渡るものと同じ。`submitting` の間と `readOnly` のときは `true`）。
- **値・検証・エラーの表示は差し込む側が持つ**。フォームは中身を知らない。値を `store.values` のスキーマに無いキーに
  置けば、`submitValues`（`onSubmit` に渡る値）に入り、`isDirty` は中身（JSON）で比べる。`store.setValue` は
  スキーマに無い名前も受け付け、その名前のエラーを消す。
- `store.validateAll()` と、送信が止まったときのフォーカスの移動・件数の読み上げは**欄だけ**を見る。差し込んだ部分の
  検証は `onSubmit` の中で行い、誤りを `store.errors`（または自分の状態）に入れて自分で表示・フォーカスする。
  `validateAll()` は `errors` を欄の誤りで置き換えるので、差し込んだ部分の誤りは送信のたびに入れ直す。
- 渡さないときの DOM と見た目は、今までと同じ（包む要素を足さない）。

## 見るだけのフォーム（`readOnly`）

保存できない人に見せるときは `<BantoForm readOnly …>` にする。欄は無効になり、送信ボタンと必須の印（`aria-required` も）を
出さず、送信のイベントが来ても `onSubmit` を呼ばない。`children`（ほかのボタン）は出る。判定はサーバーが持つ（画面の表示だけ）。
form には `banto-form--readonly` クラスが付く。`appearance="underline"` では、theme がこのクラスを見て、下線・減光・日付や
select のボタンを出さず、値を普通の文字で見せる（高さと字下げは編集時と同じ。checkbox・radio・複数選択・file は無効の見た目のまま）。

## アプリごとの権限（`AppPermissionsField`、Issue #1195 段 B5b、ADR-0042）

複数のアプリで利用者を共有する**発行元**が、利用者の画面に置く部品。参加のアプリが届けた権限を、アプリの種類
（権限名の先頭の区切り。`wh.stock.read` の `wh`）ごとに 1 つの `fieldset` にまとめ、付け外しして、種類ごとに保存する。
スキーマ駆動のフォーム（`BantoForm`）の欄ではなく、単独で置く部品（テンプレートの利用者の画面には置かない。
下流が自分の画面に import する。見本は `/ui-demo/issuer-permissions`）。

```svelte
<script lang="ts">
	import { createHttpIssuerAdmin } from '@banto/admin-core';
	import { AppPermissionsField } from '@banto/forms';

	const client = createHttpIssuerAdmin({ getToken: () => auth.getToken() });
	// account: 利用者の一覧から読んだ { id, version, permissions }（全部の種類の権限）
</script>

<AppPermissionsField
	{client}
	{account}
	{messages}
	{entryText}
	onsaved={reloadAccount}
	onreload={reloadAccount}
/>
```

- **`client`**: `listApps`・`appPermissions(aud)`・`setAccountPermissions(id, {kind, permissions, version})` の 3 つ
  （`AppPermissionsClient`）。`@banto/admin-core` の `createHttpIssuerAdmin`（REST）と `createTauriIssuerAdmin`（Tauri。
  banto はコマンドを持たないので、下流が同じ `IssuerAdmin` のメソッドを呼ぶコマンドを作り、名前は `commands` で渡す）が
  そのまま合う。forms は admin-core を import しない（型は構造で合わせる）。
- **`account`**: 画面が読んだ利用者（`{id, version, permissions}`）。保存の応答は新しい `version` を返さないので、
  **変更があった保存のあとは `onsaved` が呼ばれ、画面は利用者を読み直して新しい `account` を渡す**（`version` が変わるまで
  部品は操作を止める）。ほかの管理者が先に書いたとき（409）は、ドラフトを捨て、操作を止めたまま「読み直す」を出す
  （`onreload` で読み直して `account` を渡す）。保存の応答より先に新しい `version` の `account` が渡っていたら
  （一覧の定期の読み直しが先に届いた）、待つものが無いので操作は止めない（成功でも 409 でも。`onsaved` は呼ぶ）。422（届いていない名前・種類）は、サーバーの欄のメッセージをそのまま出す。
- **下書き**: 下書きは利用者ごと。`account.id` が変わったときだけ全部消す（同じ利用者を読み直して渡しても、ほかの
  種類の未保存の下書きは残る）。下書きは、編集を始めたときにその種類で持っていた権限を控えていて、読み直した
  `account` でその種類が変わっていたら（ほかの管理者が変えた）、その種類の下書きを捨てて `role="alert"` で編集し直しを
  促す（`messages.draftConflict`。古い下書きを新しい `version` で送ると、ほかの管理者の変更を黙って戻してしまうため）。
  保存中に `account.id` が替わったら、前の利用者の応答は欄にも `onsaved` にも反映しない。
- **届いていない権限**: 利用者が持っているが、アプリがもう届けていない権限は「届いていません」を付けて残す。
  サーバーは届いていない名前を断るので、保存するには外す。
- **無効なアプリ**: 名前は種類の見出しに印（「無効」）を付けて出す。新しく付けられるのは**有効なアプリが届けた権限だけ**
  （サーバーの登録簿が無効なアプリを除くので、選んでも 422 になる）。無効なアプリだけが届けた権限は、利用者が持って
  いれば「届いていません」として残し、外せる（`groupByKind` の `entries` と `inactiveEntries`）。
- **文言**: `messages`（`AppPermissionsMessages`、既定は日本語）。権限の表示名・説明の `labelKey`・`descriptionKey` は
  **届けたアプリの**メッセージのキーで、発行元は解決できない。`entryText(entry)` で対応づけなければ、権限名をそのまま出す。
- アクセシビリティ: 種類ごとに `fieldset`/`legend`、チェックボックスは `<label>` の中で、説明は `aria-describedby`。
  結果は `role="status"`（失敗は `role="alert"`）。保存のボタンは処理中も `aria-disabled` でフォーカスを残す。

## 依存

`dependencies`/`peerDependencies` は空。`@banto/*` 間の import もゼロ
（コアパッケージのためオプション側への依存も持たない、docs/conventions.md §4・§5）。

## 導入方法

npm レジストリには公開していない。モノレポ内では `workspace:*`、
外部リポジトリからは git サブディレクトリ依存で消費する。詳細は
[../../docs/publishing.md](../../docs/publishing.md) を参照。

## 関連ドキュメント

- 本体リポジトリ: https://github.com/tyaro/banto
- 仕様: [docs/ui-framework-spec.md §7](../../docs/ui-framework-spec.md)（汎用フォーム仕様）
