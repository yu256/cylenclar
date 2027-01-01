import { bindings, defineConfig, triggers } from "cf/config";

const databaseId = process.env.CYLENCLAR_D1_ID;
if (!databaseId) throw new Error("Set CYLENCLAR_D1_ID to the D1 database UUID.");

export default defineConfig({
  worker: {
    name: "cylenclar-api",
    compatibilityDate: "2025-03-01",
    entrypoint: "build/index.js",
    workersDev: false,
    previewUrls: false,
    triggers: [
      triggers.scheduled({
        schedule: "* * * * *",
      }),
      triggers.queue({
        maxBatchSize: 10,
        maxBatchTimeout: 30,
        name: "cylenclar-notifications",
      }),
    ],
    env: {
      DB: bindings.d1({
        name: "cylenclar-db",
        id: databaseId,
      }),
      cylenclar_notifications: bindings.queue({
        name: "cylenclar-notifications",
      }),
    },
  },
});
