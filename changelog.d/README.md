# changelog.d

PR ごとの変更の記録は、[CHANGELOG.md](../CHANGELOG.md) を直接書き換えず、ここに 1 ファイル足す
（PR どうしが CHANGELOG.md の同じ場所で衝突しないようにする）。リリースの準備 PR で
`pnpm changelog:collect` が `[Unreleased]` の末尾へまとめ、断片を消す。

## ファイル名

- `<Issue か PR の番号>.md`（例: `1378.md`）
- 同じ番号で 2 つ要るときは `<番号>-<短い英小文字の名前>.md`
- 番号の無いもの（依存の更新など）は `<短い英小文字の名前>.md`

## 中身

`CHANGELOG.md` の `[Unreleased]` に書く行そのもの。

```markdown
- fix(forms): 何がどう変わったか（#1234）。
  - **消費側への注意**: 追従が要ること。
  - **B（コピーしたテンプレート）**: 取り込むファイル。
```

- `- ` で始まる項目を 1 つ以上。続きの行は字下げする。
- 番号（`#1234`）を入れる。`[Unreleased]` に既にある項目と同じ文は、検査で止まる。
- 見出しと空行は書かない。
- 相対リンクは**リポジトリの直下から見た形**で書く（`[更新手順](docs/upgrading.md)`）。
  CHANGELOG.md へそのまま移すため。
- 改行は LF。

書式は `pnpm changelog:check`、足される項目と順番は `pnpm changelog:collect --dry-run` で確かめる。
