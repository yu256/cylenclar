#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
branch=${1:?Specify the Pages production branch}
: "${CYLENCLAR_D1_ID:?Set CYLENCLAR_D1_ID to the production D1 UUID}"

check_database() {
  node --input-type=module <<'JS'
import { readFileSync } from "node:fs";

const path = "backend/worker/.cloudflare/output/v1/workers/default/worker.config.json";
const { env } = JSON.parse(readFileSync(path, "utf8"));
if (env.DB.type !== "d1" || env.DB.id !== process.env.CYLENCLAR_D1_ID) {
  throw new Error("The built Worker does not target CYLENCLAR_D1_ID. Rebuild before deploying.");
}
JS
}

pnpm build
check_database
pnpm --dir backend/worker exec cf deploy --prebuilt --dry-run

printf 'D1: %s\nPages: %s\n' "$CYLENCLAR_D1_ID" "$branch"
read -r -p 'Type deploy to apply migrations and deploy to production: ' answer
if [[ "$answer" != deploy ]]; then
  echo 'Deployment cancelled.'
  exit 0
fi

check_database
pnpm --dir backend/worker exec cf d1 migrations apply "$CYLENCLAR_D1_ID"
pnpm --dir backend/worker exec cf deploy --prebuilt
pnpm --dir frontend exec wrangler pages deploy dist --project-name cylenclar --branch "$branch"
