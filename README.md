# Cylenclar

Cylenclar は、サブスクリプションの請求日や解約期限を、普段の予定と一緒に管理できるカレンダーアプリです。自分の Cloudflare アカウントにデプロイして使えます。

## 主な機能

- 契約内容から無料トライアルの終了日、請求日、更新日、解約期限を計算してカレンダーに表示
- 未対応の予定や契約を一覧で確認し、まとめて完了に変更
- 予定の開始時刻や契約の期限に合わせて Web Push で通知
- 表示中のタイムゾーンに応じて、日本、韓国、シンガポール、英国、フランス、米国の祝日を表示
- PWA としてホーム画面に追加して起動

## 開発環境

### 前提条件

Node.js 26、pnpm 12、[rustup](https://rustup.rs/) を用意します。Rust は `backend/rust-toolchain.toml` で指定した stable を使います。以下のコマンドはリポジトリのルートで Bash から実行します。

テストと静的検査だけを実行する場合は、[検証手順](#テストと静的検査)に進んでください。

### ローカルで起動する

初回は pnpm が Cargo で `worker-build` をコンパイルします。Linux ではビルドツール、pkg-config、OpenSSL の開発用パッケージも必要です。

以下の UUID はローカル開発用です。**D1 の操作で `--local` を省くと、リモートのデータベースが対象になります。**

```bash
pnpm install --frozen-lockfile
export CYLENCLAR_D1_ID=00000000-0000-4000-8000-000000000001
export CYLENCLAR_DEV_USER_ID=00000000-0000-4000-8000-000000000002
pnpm --dir backend/worker exec cf d1 migrations apply "$CYLENCLAR_D1_ID" --local
pnpm dev
```

Worker が起動したら http://localhost:5173 を開きます。Rust の変更を反映するには `pnpm dev` を再起動します。

- 新しいシェルでは、上の 2 つの `export` を実行してから `pnpm dev` を起動します。ローカル D1 のデータは `backend/worker/.cloudflare/state` に保存されます。
- Vite は `/api` 宛てのリクエストに開発用の利用者 ID を付けて `http://127.0.0.1:8787` に転送します。`VITE_API_PROXY_TARGET` を設定した場合、Vite は開発用の利用者 ID を付けません。

### テストと静的検査

CI と同じ検証には、フロントエンドの依存関係と Rust の開発環境があれば十分です。次の手順では `worker-build` のコンパイルを省けます。D1 の設定も不要です。

```bash
pnpm --filter ./frontend install --frozen-lockfile --ignore-scripts
pnpm verify
```

依存関係をすべてインストール済みなら、`pnpm verify` だけで検証できます。

### 開発用コマンド

| コマンド | 内容 |
|---|---|
| `pnpm fmt` | Oxfmt と rustfmt で整形 |
| `pnpm fmt:check` | ファイルを変更せずに整形を確認 |
| `pnpm check` | Oxlint で型検査と lint を実行し、Clippy で Rust のコードを検査 |
| `pnpm test` | Vitest と Rust のテストを実行 |
| `pnpm verify` | `fmt:check`、`check`、`test` を順に実行 |
| `pnpm build` | フロントと API の Worker をビルド（[本番環境への反映](#本番環境への反映)の環境変数が必要） |
| `pnpm --dir frontend generate:holidays` | 2020〜2050 年の祝日データを再生成 |

依存関係を更新するときは、公開から 7 日以上経過したバージョンを選びます。Cargo のコマンドは `backend/.cargo/config.toml` が読み込まれるよう、`backend` 以下で実行してください。

## デプロイ

フロントエンドの Worker `cylenclar` は Workers Static Assets から画面を配信します。`/api` と `/api/*` は Cloudflare Access の JWT を検証してから、サービスバインディング `API` 経由で非公開の Rust Worker `cylenclar-api` に転送します。予定と契約は D1 に保存し、通知の配信には Cloudflare Queues を使います。

標準の配信先は `https://cylenclar.<アカウントのサブドメイン>.workers.dev` です。独自ドメインは任意です。API の Worker では `workers.dev` を無効にし、両方の Worker でプレビュー URL を無効にしています。

[開発環境の前提条件](#前提条件)を満たしたうえで、Cloudflare にログインします。

```bash
pnpm install --frozen-lockfile
backend/worker/node_modules/.bin/cf auth login
```

設定済みの環境を更新する場合は、[本番環境への反映](#本番環境への反映)に進んでください。

### 初回のセットアップ

新規環境でのみ D1 と Queue を作成します。D1 の作成結果に表示される UUID は本番用のビルドとマイグレーションで使います。

```bash
backend/worker/node_modules/.bin/cf d1 create --name cylenclar-db
backend/worker/node_modules/.bin/cf queues create --queue-name cylenclar-notifications
```

### 配信先と Cloudflare Access の設定

- **workers.dev を使う場合**は、Cloudflare ダッシュボードの Workers & Pages でアカウントのサブドメインを確認します。未設定なら作成してください。`CYLENCLAR_HOSTNAME` は設定しません。
- **独自ドメインを使う場合**は、Cloudflare で管理するホスト名を `CYLENCLAR_HOSTNAME` に設定します。この場合、フロントエンドの `workers.dev` は無効になります。

デプロイ前に [Cloudflare Access](https://one.dash.cloudflare.com) で配信先のホスト名全体を保護し、利用を許可するユーザーを指定します。署名方式は RS256 を使います。API の利用者 ID には検証済みの JWT の `sub` を使います。

Pages から移行する場合は既存の D1、Queue、Access アプリケーションを引き継ぎます。`pages.dev` の URL は Workers に移せません。既存の独自ドメインを使う場合は、切り替え時に Pages 側の割り当てを解除してから Worker に割り当てます。ホスト名が変わる場合は Access の対象に新しいホスト名を追加し、新しい URL で通知先のブラウザを再登録してください。

### パスキーでログインする（任意）

Cloudflare Access で[パスキー](https://developers.cloudflare.com/cloudflare-one/integrations/identity-providers/passkeys/)を有効にすると、毎回メールで確認コードを受け取らずにログインできます。アプリの再デプロイは不要です。

1. Cloudflare Zero Trust の **Integrations → Identity providers** で、一覧に **Passkeys** がなければ追加します。登録済みの端末で認証画面を自動的に開くには、**Automatically prompt on the login page** を有効にします。
2. **Access controls → Applications** で Cylenclar のアプリケーションを編集し、**Login methods** で **Passkeys** と **One-time PIN** を選んで保存します。端末の紛失時にもメールでログインできるように、One-time PIN を残します。

初めて登録するときは、Cylenclar のログイン画面で **Sign in with a passkey → Don't have a passkey? Set one up** を選びます。普段使っているメールアドレスで本人確認を済ませ、パスキーに名前を付けて **Add passkey** を選び、端末の案内に従って保存します。

### Web Push の設定（任意）

VAPID 鍵ペアがない場合だけ、次のコマンドで生成します。秘密鍵はホームディレクトリの `cylenclar-vapid.pem` に保存します。同名のファイルがある場合は上書きせずに終了します。

```bash
node --input-type=module <<'JS'
import { generateKeyPairSync } from "node:crypto";
import { writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const { privateKey } = generateKeyPairSync("ec", { namedCurve: "prime256v1" });
writeFileSync(join(homedir(), "cylenclar-vapid.pem"),
  privateKey.export({ type: "pkcs8", format: "pem" }), { flag: "wx", mode: 0o600 });
JS
```

通知設定を開くと、API が署名用の秘密鍵から公開鍵を取り出してブラウザに渡します。既存の鍵を使い続ける場合、フロントのビルドや再デプロイに鍵の設定は不要です。

Worker の初回デプロイ後に、Cloudflare のダッシュボードで `cylenclar-api` に次のシークレットを登録します。

| シークレット | 値 |
|---|---|
| `VAPID_PRIVATE_KEY_PEM` | 秘密鍵ファイルの内容全体（PKCS#8 形式の PEM） |
| `VAPID_SUBJECT` | 連絡先の `mailto:` URI またはアプリの URL |

設定後にアプリの「通知設定」で「ブラウザを登録」を選び、通知を許可します。

### 本番環境への反映

既存の環境では、[料金の移行](backend/worker/migrations/0002_pricing.sql)で契約ごとの料金を通常料金と回数限定の料金に分けます。移行前に D1 のバックアップを取ってください。通常料金が末尾にないなど、変換できない契約があると移行は停止します。移行後は旧 API で料金を読み書きできません。

配信するコミットをチェックアウトし、作業ツリーに意図しない変更がないことを確認します。以下は `workers.dev` を使う例です。`CLOUDFLARE_ACCESS_AUD` には Access アプリケーションの Audience タグを指定します。独自ドメインを使う場合は `unset CYLENCLAR_HOSTNAME` を `export CYLENCLAR_HOSTNAME=calendar.example.com` のように書き換えてください。

```bash
export CYLENCLAR_D1_ID='<本番の D1 の UUID>'
unset CYLENCLAR_HOSTNAME
export CLOUDFLARE_ACCESS_DOMAIN='https://<team>.cloudflareaccess.com'
export CLOUDFLARE_ACCESS_AUD='<Audience タグ>'
pnpm run deploy:production
```

両方の Worker をビルドし、配信先と認証設定を照合してからドライランします。表示された D1 の UUID と配信先を確認してください。**`deploy` と入力すると本番環境を変更します。** 設定を再照合し、D1 のマイグレーション、API、フロントエンドの順に反映します。

設定を変更する場合は、何も入力せず Enter キーを押して中止し、設定後にコマンドを実行し直してください。

## ライセンス

[MIT](LICENSE)
