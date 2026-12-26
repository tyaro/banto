# セキュリティ / Security

## 脆弱性の報告

脆弱性を見つけたら、**公開の Issue や PR には書かず**、GitHub の非公開の報告で知らせてください。

1. [Security タブの「Report a vulnerability」](https://github.com/tyaro/banto/security/advisories/new) を開く
2. 影響する版（タグ）・再現の手順・想定される影響を書いて送る（日本語でも英語でもよい）

個人で保守しているため、返答の期限は約束できませんが、1 週間以内の最初の返答を目安にしています。
直した版を出してから、GitHub の Security Advisory で公表します。

## 対象の版

直すのは**最新のリリース**だけです。古い版への修正の取り込みはしません。上げ方は
[docs/upgrading.md](docs/upgrading.md) を見てください。

## 対象の範囲

- このリポジトリの crate（`banto-*`）・パッケージ（`@banto/*`）・テンプレート（`apps/admin-template`）
- テンプレートから作られたアプリの問題は、まずそのアプリの作者へ。原因が banto 側にあれば、こちらへ
- LAN のサーバーが既定で平文の HTTP なのは、信頼できるネットワークで使う前提の仕様です。TLS にする方法は
  [docs/recipes/lan-access.md](docs/recipes/lan-access.md)

## Reporting a vulnerability (English)

Please do **not** open a public issue or pull request. Use GitHub's private reporting instead:
[Report a vulnerability](https://github.com/tyaro/banto/security/advisories/new). Include the affected
version (tag), steps to reproduce and the expected impact.

This project is maintained by one person, so response times are not guaranteed; the aim is a first reply
within a week. Only the **latest release** receives fixes. For an app built from this template, contact
that app's author first.
