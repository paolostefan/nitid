//! Generate the playground's example list from the `samples/` corpus.
//!
//! Run by `predev` and `prebuild`; the output is gitignored because it is a
//! pure projection of the repository. Keeping the corpus as the only source
//! means a new `samples/*.nt` shows up in the dropdown with no extra edit.

import { readdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const samplesDir = resolve(here, "../../samples");
const outputPath = resolve(here, "../src/examples.json");

/** Samples that need external libraries still transpile; they are fine to show. */
const entries = await readdir(samplesDir);
const names = entries
  .filter((name) => name.endsWith(".nt"))
  .map((name) => name.slice(0, -".nt".length))
  .sort((a, b) => {
    if (a === "hello") return -1;
    if (b === "hello") return 1;
    return a.localeCompare(b);
  });

const examples = [];
for (const name of names) {
  const source = await readFile(join(samplesDir, `${name}.nt`), "utf8");
  examples.push({ name, source });
}

await writeFile(outputPath, `${JSON.stringify(examples, null, 2)}\n`, "utf8");
console.log(`[examples] ${examples.length} samples -> src/examples.json`);
