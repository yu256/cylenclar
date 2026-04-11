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

## Quick Start

> [!NOTE]
> 前提: [mise](https://mise.jdx.dev) がインストール済みであること。

```bash
# 1. リポジトリをクローン
git clone https://github.com/yu256/Cylenclar.git && cd Cylenclar

# 2. ツールチェーンをインストール
mise install

# 3. wrangler.toml を用意
cp backend/worker/wrangler.toml.example backend/worker/wrangler.toml
# database_id を自分の D1 データベース ID に書き換える

# 4. フロントエンドの依存をインストール
cd frontend && pnpm install && cd ..

# 5. ローカル D1 にスキーマを適用
mise run migrate-local

# 6. 開発サーバーを起動
mise run dev-backend   # 別ターミナルで
mise run dev-frontend
```

Vite が `/api/*` を Worker の dev server (`http://127.0.0.1:8787`) に自動プロキシします。

## Setup

本番環境へのデプロイ手順です。

### Cloudflare リソースの作成

```bash
wrangler d1 create cylenclar-db
wrangler queues create cylenclar-notifications
```

`wrangler d1 create` が出力する `database_id` を `backend/worker/wrangler.toml` に設定してください。

### VAPID キー（Web Push）

```bash
npx web-push generate-vapid-keys
```

```bash
cd backend/worker
wrangler secret put VAPID_PRIVATE_KEY_PEM
wrangler secret put VAPID_SUBJECT   # mailto: URI またはアプリの URL
```

### 認証（Cloudflare Access）

[Zero Trust ダッシュボード](https://one.dash.cloudflare.com) で Self-hosted アプリケーションを追加し、Pages のドメインを保護します。

Pages Functions に以下の環境変数を設定してください:

| 変数 | 値 |
|---|---|
| `CLOUDFLARE_ACCESS_DOMAIN` | `https://<team>.cloudflareaccess.com` |
| `CLOUDFLARE_ACCESS_AUD` | Access アプリケーションの Audience タグ |

Pages Functions の Access Plugin が JWT を検証し、認証済みユーザーの `sub` を `x-authenticated-user-id` ヘッダーとして Worker に転送します。

### デプロイ

```bash
# フロントエンド .env を作成
cp frontend/.env.production.example frontend/.env.production
# VITE_VAPID_PUBLIC_KEY を設定

mise run deploy
```

> [!TIP]
> デバッグ目的で Worker を直接公開する場合は `backend/worker/wrangler.toml` に `FRONTEND_ORIGIN` を設定してください。未設定時は CORS ヘッダーを出力しません。

## Development

```bash
mise tasks   # 利用可能なタスク一覧
```

| コマンド | 説明 |
|---|---|
| `mise run dev-frontend` | フロントエンド dev server |
| `mise run dev-backend` | バックエンド dev server |
| `mise run test` | 全テスト実行 |
| `mise run lint` | 全 lint 実行 |
| `mise run fmt` | 全フォーマット実行 |

Worker の dev server が `http://127.0.0.1:8787` 以外で起動する場合は `VITE_API_PROXY_TARGET` で上書きできます。

本番と同じ認証フローをローカルで試すには `wrangler pages dev` を使ってください。

### マイグレーション

スキーマ変更は `backend/worker/migrations/` に番号付き SQL ファイルとして追加し、`wrangler d1 migrations` で管理します。適用済みの追跡は自動です。

```bash
mise run migrate-local    # ローカル D1 に未適用分を適用
mise run migrate-remote   # リモート D1 に未適用分を適用
```

`mise run deploy` はデプロイ前にリモートマイグレーションを自動適用します。

## License

[MIT](LICENSE)
