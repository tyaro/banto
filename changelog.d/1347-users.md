- feat(admin-template): ユーザー管理の画面を一覧が主の形にした（#1347）。作成は商品の一覧と同じ位置・見た目の
  「新規作成」から開き、設定の「入力の表示」に従ってドロワーかダイアログで出る。入力の途中で閉じる・画面を
  離れるときは確認し、閉じたら入力（パスワードを含む）を残さない。編集の欄は行を選んだときだけ出て、閉じる
  ボタンで閉じられる（それまで一覧は全幅）。選んだアカウントが一覧から消えたら閉じる。認可・監査・API は変えない。
  - **B（コピーしたテンプレート）**: `routes/(app)/users/+page.svelte` と `messages/{ja,en}.json`
    （`users.selectPrompt`・`users.selectHint` を削除、`users.createHeading`・`users.listDesc` の文言を変更。
    画面の文言を上書きしている場合は、削除した 2 キーの上書きは使われなくなる）。試験を写している場合は
    `e2e/tests/smoke.spec.ts`・`e2e/demo/{admin-readonly,client-texts,users-layout}.spec.ts`・
    `e2e/visual/{a11y,users-form-messages}.spec.ts`・`e2e/tests-public-viewer/with-login/public-viewer-login.spec.ts`。
