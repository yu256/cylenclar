# Cylenclar

サブスクや契約の「うっかり課金」を防ぐカレンダーアプリ。

サブスクを登録するだけで、無料トライアルの終了日・次の請求日・解約締切といった日付がカレンダーに自動で並びます。ふだんの予定も一緒に管理できるので、「気づいたら課金されていた」をなくせます。

Cloudflare の無料枠だけで運用でき、データは自分の D1 データベースに閉じます。

<!-- ## Screenshots -->

<!-- TODO: add screenshots -->

## Features

- **契約マイルストーンの自動算出** — サブスクや契約を登録すると、請求・更新・解約締切などの日付を自動で導出
- **統合カレンダー** — 導出された日付と通常の予定をひとつのカレンダーで俯瞰
- **要対応アイテム** — 解約締切が迫っている契約など、アクションが必要な項目を一覧で通知
- **Web Push リマインド** — 任意のタイミング（分単位）で期限前に通知
- **PWA 対応** — モバイルにインストールしてネイティブアプリのように使える
- **日本の祝日表示**

## ローカルで起動する

Node.js 26、pnpm 12、[rustup](https://rustup.rs/) を用意します。初回は pnpm が Cargo で `worker-build` をコンパイルします。Linux ではビルドツール、pkg-config、OpenSSL の開発用パッケージも必要です。

リポジトリのルートで次を実行します。以下の UUID はローカル専用です。

```bash
pnpm install --frozen-lockfile
export CYLENCLAR_D1_ID=00000000-0000-4000-8000-000000000001
export CYLENCLAR_DEV_USER_ID=00000000-0000-4000-8000-000000000002
pnpm --dir backend/worker exec cf d1 migrations apply "$CYLENCLAR_D1_ID" --local
pnpm dev
```

Worker のビルドが終わったら http://localhost:5173 を開きます。Rust の変更を反映するには `pnpm dev` を再起動してください。

- Vite は `/api` 宛ての通信を `http://127.0.0.1:8787` に転送します。開発用の利用者 ID を付けるのは、転送先を `VITE_API_PROXY_TARGET` で変更していない場合だけです。
- ローカル D1 は `backend/worker/.cloudflare/state` に保存されます。Wrangler の `.wrangler` にあるデータは自動で移行されません。**ローカルでマイグレーションを実行するときは必ず `--local` を指定してください。**

## 開発と検証

| コマンド | 内容 |
|---|---|
| `pnpm fmt` | Oxfmt と rustfmt で整形 |
| `pnpm check` | Oxlint で型と lint を検査し、Clippy を実行 |
| `pnpm test` | Vitest と Rust のテストを実行 |
| `pnpm verify` | CI と同じ順に整形の確認、静的検査、テストを実行 |
| `pnpm build` | Pages と Worker の配信用ファイルを生成 |
| `pnpm --dir frontend generate:holidays` | 2020〜2050 年の祝日データを再生成 |

検証だけなら、最初のインストールを次の手順に置き換えると、Worker 用の CLI のコンパイルを省けます。D1 の設定も不要です。

```bash
pnpm --filter ./frontend install --frozen-lockfile --ignore-scripts
pnpm verify
```

依存関係の更新時は、公開から 7 日以上経過したバージョンを選びます。Cargo のコマンドは `backend/.cargo/config.toml` が読み込まれるよう、`backend` 以下で実行してください。

## Cloudflare にデプロイする

### 初期設定

Cloudflare にログインし、新規環境の場合だけ D1 と Queue を作成します。

```bash
pnpm --dir backend/worker exec cf d1 create --name cylenclar-db
pnpm --dir backend/worker exec cf queues create --queue-name cylenclar-notifications
```

- 既存環境では、旧 `backend/worker/wrangler.toml` の `database_id` を `CYLENCLAR_D1_ID` に設定します。新規環境では作成した D1 の UUID を使います。
- [Cloudflare Access](https://one.dash.cloudflare.com) で Pages のドメインを保護し、Pages Functions に `CLOUDFLARE_ACCESS_DOMAIN`（`https://<team>.cloudflareaccess.com`）と `CLOUDFLARE_ACCESS_AUD`（アプリケーションの Audience タグ）を設定します。Pages Functions は JWT を検証し、利用者の `sub` を `x-authenticated-user-id` としてサービスバインディング `API` 経由で非公開の Worker に渡します。
- Web Push を使う場合は VAPID 鍵ペアを用意します。`frontend/.env.production.example` を `frontend/.env.production` にコピーし、公開鍵を `VITE_VAPID_PUBLIC_KEY` に設定します。Worker のシークレットに `VAPID_PRIVATE_KEY_PEM`（PEM 形式の秘密鍵）と `VAPID_SUBJECT`（mailto URI またはアプリの URL）を登録します。

### ビルドと配信

本番の D1 の UUID を設定してから、Worker の配信内容を確認します。

```bash
export CYLENCLAR_D1_ID='<本番の D1 の UUID>'
pnpm build
pnpm --dir backend/worker exec cf deploy --prebuilt --dry-run
```

以下は本番を変更します。`backend/worker/migrations/` の未適用の SQL、Worker、Pages の順に反映します。Pages の配信と、cf CLI が内部で呼び出す Worker のビルドには Wrangler を使います。

```bash
pnpm --dir backend/worker exec cf d1 migrations apply "$CYLENCLAR_D1_ID" &&
  pnpm --dir backend/worker exec cf deploy --prebuilt &&
  pnpm --dir frontend exec wrangler pages deploy dist --project-name cylenclar
```

## License

[MIT](LICENSE)
