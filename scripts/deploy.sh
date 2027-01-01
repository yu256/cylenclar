#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
: "${CYLENCLAR_D1_ID:?Set CYLENCLAR_D1_ID to the production D1 UUID}"

check_targets() {
  node --input-type=module <<'JS'
import { readFileSync } from "node:fs";

function config(directory) {
  const path = directory + "/.cloudflare/output/v1/workers/default/worker.config.json";
  return JSON.parse(readFileSync(path, "utf8"));
}

const api = config("backend/worker");
const frontend = config("frontend");
if (api.env.DB.type !== "d1" || api.env.DB.id !== process.env.CYLENCLAR_D1_ID) {
  throw new Error("The built Worker does not target CYLENCLAR_D1_ID. Rebuild before deploying.");
}
const hostname = process.env.CYLENCLAR_HOSTNAME;
const domains = frontend.domains ?? [];
const matchesTarget = hostname
  ? frontend.workersDev === false && domains.length === 1 && domains[0] === hostname
  : frontend.workersDev === true && domains.length === 0;
if (!matchesTarget || frontend.previewUrls !== false ||
    frontend.name !== "cylenclar" ||
    frontend.env.API.worker !== api.name ||
    frontend.env.CLOUDFLARE_ACCESS_DOMAIN.value !== new URL(process.env.CLOUDFLARE_ACCESS_DOMAIN).origin ||
    frontend.env.CLOUDFLARE_ACCESS_AUD.value !== process.env.CLOUDFLARE_ACCESS_AUD) {
  throw new Error("The frontend target or Access configuration changed. Rebuild before deploying.");
}
JS
}

pnpm build
check_targets
pnpm --dir backend/worker exec cf deploy --prebuilt --dry-run
pnpm --dir frontend exec cf deploy --prebuilt --dry-run

printf 'D1: %s\nFrontend: %s\n' "$CYLENCLAR_D1_ID" "${CYLENCLAR_HOSTNAME:-cylenclar.<subdomain>.workers.dev}"
read -r -p 'Type deploy to apply migrations and deploy to production: ' answer
if [[ "$answer" != deploy ]]; then
  echo 'Deployment cancelled.'
  exit 0
fi

check_targets
pnpm --dir backend/worker exec cf d1 migrations apply "$CYLENCLAR_D1_ID"
pnpm --dir backend/worker exec cf deploy --prebuilt
pnpm --dir frontend exec cf deploy --prebuilt
