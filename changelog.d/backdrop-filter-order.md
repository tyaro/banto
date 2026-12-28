- fix(theme): 本番ビルドの CSS から無印の `backdrop-filter` が消え、Chromium・Firefox の glass でカード・サイドバー・
  メニュー・`Modal`・`Drawer` などのぼかしが効いていなかったのを直した（#1355 の作業で発見）。圧縮（lightningcss）は、
  同じ規則で `-webkit-backdrop-filter` が無印より後ろにあると無印を捨てる。`-webkit-` を先に書く順にそろえ、
  `pnpm verify:architecture` の rule `backdrop-filter-order` で守る。ぼかした要素は中の `position: fixed` の基準に
  なるので、`SurfaceCard`・`Modal`・`Drawer`・ドックの面と窓は、中にモーダルが出ている間は自分のぼかしを外す
  （中から開いた `Modal` が器の幅に閉じ込められない）。閉じた `Menu` は配置に残さない（カードの中でページの高さを
  伸ばしていた）。
  - **消費側への注意**: glass の見た目が変わる（standard・control-room は変わらない）。自分の CSS で両方を併記して
    いる所は `-webkit-` を先にする。glass のカードやドックの面の中に `position: fixed` の要素を自分で置いている所は、
    その器が基準になるので位置を確かめる（座標に出すメニューは `Menu` の `openAt()`）。
  - **B（コピーしたテンプレート）**: `apps/admin-template/src/lib/components/Header.svelte`・`Sidebar.svelte`、
    `routes/login/+page.svelte`、`routes/(app)/settings/settings.css`、`routes/(app)/tree/workspace/WorkspaceTree.svelte`
    （行のメニューを `Menu` の `openAt()` で開く）。検査は `scripts/verify-architecture.mjs`・
    `scripts/lib/backdrop-filter-order.mjs`。
