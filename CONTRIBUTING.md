# 参加のしかた / Contributing

Banto は個人で保守しています。返答や対応の期限は約束できませんが、不具合の報告と要望は歓迎します。

## 不具合の報告・要望・質問

[Issue](https://github.com/tyaro/banto/issues) に書いてください（日本語でも英語でもよい）。決まった書式はありません。
不具合なら、次があると調べやすくなります。

- 使っている版（タグ）
- 再現の手順と、期待した動き・実際の動き
- 環境（OS、デスクトップ版か LAN のブラウザか、SQLite か PostgreSQL か）

**脆弱性は Issue や PR に書かず**、[SECURITY.md](SECURITY.md) の手順で非公開で知らせてください。
テンプレートから作られたアプリの問題は、まずそのアプリの作者へ知らせてください。

## プルリクエスト

**書き始める前に、Issue で相談してください。** 入れるかどうかと進め方を先に決めます。
相談のないプルリクエストは、内容にかかわらず閉じることがあります。誤字やリンク切れのような小さな直しは、相談なしで構いません。

出す前に確かめること:

- [ ] Issue で方針が決まっていて、PR の本文にその番号を書いた（誤字やリンク切れのような小さな直しを除く）
- [ ] [docs/conventions.md](docs/conventions.md) の不変条件を守っている
- [ ] 変えた動きを確かめる試験を足した
- [ ] `pnpm format:check`・`pnpm lint`・`pnpm check`・`pnpm test` が通る（Rust を変えたら `cargo test` も）
- [ ] 利用者に関わる変更なら、[changelog.d/](changelog.d/README.md) に記録を足した

開発の始め方は [README の「開発」](README.md#開発)、どの作業で何を読むかは [AGENTS.md](AGENTS.md) にあります。
取り込んだ変更は、このリポジトリと同じ [MIT ライセンス](LICENSE)で公開します。

## Contributing (English)

This project is maintained by one person, so response times are not guaranteed.

- **Bug reports, requests and questions** are welcome as [issues](https://github.com/tyaro/banto/issues), in
  Japanese or English. For a bug, please include the version (tag), steps to reproduce, and your environment.
- **Vulnerabilities**: do not open an issue or pull request. Follow [SECURITY.md](SECURITY.md).
- **Pull requests**: please open an issue and agree on the approach first. Pull requests without prior
  discussion may be closed. Small fixes such as typos and broken links are fine without one.
- Before opening a pull request, go through the checklist above: the number of the agreed issue
  in the description (except for small fixes), the invariants in
  [docs/conventions.md](docs/conventions.md), tests for changed behavior, `pnpm format:check`, `pnpm lint`,
  `pnpm check` and `pnpm test` (plus `cargo test` for Rust), and a [changelog.d/](changelog.d/README.md) entry
  if users are affected.
- Accepted changes are released under the [MIT License](LICENSE).
