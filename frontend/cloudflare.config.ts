import { bindings, defineConfig } from "cf/config";

const { CYLENCLAR_HOSTNAME, CLOUDFLARE_ACCESS_DOMAIN, CLOUDFLARE_ACCESS_AUD } = process.env;
if (!CLOUDFLARE_ACCESS_DOMAIN || !CLOUDFLARE_ACCESS_AUD) {
  throw new Error("Set CLOUDFLARE_ACCESS_DOMAIN and CLOUDFLARE_ACCESS_AUD.");
}

const issuer = new URL(CLOUDFLARE_ACCESS_DOMAIN);
if (issuer.protocol !== "https:" || !issuer.hostname.endsWith(".cloudflareaccess.com")) {
  throw new Error("Expected an HTTPS Cloudflare Access team domain.");
}

export default defineConfig({
  worker: {
    name: "cylenclar",
    compatibilityDate: "2026-03-09",
    entrypoint: "./worker/index.ts",
    domains: CYLENCLAR_HOSTNAME ? [CYLENCLAR_HOSTNAME] : [],
    workersDev: !CYLENCLAR_HOSTNAME,
    previewUrls: false,
    assets: {
      notFoundHandling: "single-page-application",
      runWorkerFirst: ["/api", "/api/*"],
    },
    env: {
      API: bindings.worker({ worker: "cylenclar-api" }),
      CLOUDFLARE_ACCESS_DOMAIN: bindings.text(issuer.origin),
      CLOUDFLARE_ACCESS_AUD: bindings.text(CLOUDFLARE_ACCESS_AUD),
    },
  },
});
