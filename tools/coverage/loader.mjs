// Registers frontend coverage hooks. Loaded with `node --import` by
// tools/coverage/frontend.mjs; the tests themselves are unchanged.
import { mkdtempSync, rmSync } from "node:fs";
import { register } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";

const bundleDirectory = mkdtempSync(path.join(tmpdir(), "trainerpro-coverage-"));
register(new URL("./hooks.mjs", import.meta.url), { data: { bundleDirectory } });
process.on("exit", () => rmSync(bundleDirectory, { recursive: true, force: true }));
