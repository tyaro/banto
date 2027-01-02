- fix(admin-template): 画面ごとに `document.title`（「<画面名> - Banto」）を付ける。題名が常に
  `Banto` だったため、画面を移っても SvelteKit の読み上げの文が変わらず、スクリーンリーダーが何も
  読まなかった（WCAG 2.4.2）。
  ナビの件数のリンクで、すでに開いている一覧を絞ったときは題名が変わらないので、項目の名前と件数を読む
  （`CountLinkAnnouncer.svelte`）。
  - **消費側への注意**: 移動の後は読み上げの領域（`#svelte-announcer`）に画面名が入るので、
    e2e の `getByText('商品')` のような部分一致が 2 件に当たることがある（`main` の中に絞るか `exact` にする）。
    `<svelte:head><title>` を持つ独自の画面は、`src/lib/documentTitle.ts` の `OWN_TITLE` に
    ルートを足さないと、ルートのレイアウトの題名に上書きされ得る。
  - **B（コピーしたテンプレート）**: `src/lib/documentTitle.ts`（と試験）、`src/routes/+layout.svelte`、
    `src/lib/navigation.ts`（`BRAND` の export）、`e2e/visual/document-title.spec.ts`、`e2e/demo/count-link-announcement.spec.ts`、`e2e/visual/app-name.ts`、
    `e2e/visual/message-trial.spec.ts`、
    `src/lib/components/CountLinkAnnouncer.svelte`、`src/lib/countLinkAnnouncement.ts`（と試験）、`Sidebar.svelte`（`onCountLink` が押した操作と文を渡す）、
    `src/routes/(app)/+layout.svelte`。
