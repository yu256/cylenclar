import { readdirSync } from "node:fs";
import { defineConfig, type OxlintConfig } from "oxlint";

const features = readdirSync(new URL("./src/features", import.meta.url), { withFileTypes: true })
  .filter((entry) => entry.isDirectory())
  .map((entry) => entry.name);

function boundaries(names: string[]): OxlintConfig["rules"] {
  return {
    "no-restricted-imports": [
      "error",
      {
        patterns: [
          {
            regex: `^(@/features/|(?:[.][.]?/)+(?:features/)?)(?:${names.join("|")})/`,
            message: "Import a feature through its public index.ts.",
          },
        ],
      },
    ],
  };
}

export default defineConfig({
  ignorePatterns: ["node_modules/**", "dist/**", ".wrangler/**", ".cloudflare/**"],
  rules: boundaries(features),
  overrides: [
    ...features.map((owner) => ({
      files: [`src/features/${owner}/**`],
      rules: boundaries(features.filter((name) => name !== owner)),
    })),
    {
      files: ["src/shared/**"],
      rules: {
        "no-restricted-imports": [
          "error",
          {
            patterns: [
              {
                regex: "^(@/|(?:[.][.]?/)+)features/",
                message: "Shared code cannot depend on features.",
              },
            ],
          },
        ],
      },
    },
  ],
});
