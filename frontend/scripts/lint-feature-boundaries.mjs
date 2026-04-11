/**
 * Enforces vertical-slice feature boundaries:
 * - No deep imports into features/<name>/ from outside that feature
 * - Only features/<name>/index.ts is importable externally
 */

import { readdir, readFile } from "node:fs/promises";
import { join, relative, sep } from "node:path";

const SRC = new URL("../src", import.meta.url).pathname.replace(/^\/([A-Z]:)/, "$1");

async function walk(dir) {
  const entries = await readdir(dir, { withFileTypes: true });
  const files = [];
  for (const e of entries) {
    const full = join(dir, e.name);
    if (e.isDirectory()) {
      if (e.name === "node_modules") continue;
      files.push(...(await walk(full)));
    } else if (/\.[tj]sx?$/.test(e.name)) {
      files.push(full);
    }
  }
  return files;
}

function featureName(filePath) {
  const rel = relative(SRC, filePath).split(sep);
  if (rel[0] === "features" && rel.length > 1) return rel[1];
  return null;
}

const DEEP_IMPORT_RE = /from\s+["']@\/features\/([^/"']+)\/([^"']+)["']/g;

const violations = [];
const files = await walk(SRC);

for (const file of files) {
  const ownerFeature = featureName(file);
  const content = await readFile(file, "utf-8");

  for (const match of content.matchAll(DEEP_IMPORT_RE)) {
    const targetFeature = match[1];
    if (targetFeature === ownerFeature) continue;
    violations.push({
      file: relative(SRC, file),
      import: match[0],
      target: targetFeature,
    });
  }
}

if (violations.length > 0) {
  console.error("Feature boundary violations found:\n");
  for (const v of violations) {
    console.error(`  ${v.file}`);
    console.error(`    ${v.import}\n`);
  }
  process.exit(1);
} else {
  console.log("No feature boundary violations.");
}
