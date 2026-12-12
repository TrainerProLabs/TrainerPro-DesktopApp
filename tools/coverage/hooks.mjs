// Module hooks for frontend coverage.
//
// The frontend tests compile TypeScript with esbuild or Vite and import the
// result as a base64 `data:` URL. Node's coverage reporter cannot map those
// back to source files. These hooks make test files import esbuild and Vite
// through wrappers that add inline source maps, and load each `data:` module
// from a real file so the source map resolves to frontend/*.ts.
import { createHash } from "node:crypto";
import { writeFileSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const REPOSITORY_ROOT = new URL("../../", import.meta.url).href;
const FRONTEND_ROOT = new URL("frontend/", REPOSITORY_ROOT).href;
const BASE64_MODULE_PREFIX = "data:text/javascript;base64,";
const WRAPPERS = {
  esbuild: new URL("./esbuild.mjs", import.meta.url).href,
  vite: new URL("./vite.mjs", import.meta.url).href,
};

let bundleDirectory;

export function initialize(data) {
  bundleDirectory = data.bundleDirectory;
}

export async function resolve(specifier, context, next) {
  const fromTest = context.parentURL?.startsWith(FRONTEND_ROOT);
  if (fromTest && Object.hasOwn(WRAPPERS, specifier)) {
    return { url: WRAPPERS[specifier], shortCircuit: true };
  }
  if (specifier.startsWith(BASE64_MODULE_PREFIX)) {
    const code = Buffer.from(specifier.slice(BASE64_MODULE_PREFIX.length), "base64").toString();
    const file = path.join(bundleDirectory, `${createHash("sha1").update(code).digest("hex")}.mjs`);
    writeFileSync(file, code);
    return { url: pathToFileURL(file).href, shortCircuit: true };
  }
  return next(specifier, context);
}
