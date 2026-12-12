// esbuild as the frontend tests see it under coverage: every build carries an
// inline source map whose paths resolve from the repository root.
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const REPOSITORY_ROOT = fileURLToPath(new URL("../../", import.meta.url));
const esbuild = createRequire(new URL("../../package.json", import.meta.url))("esbuild");

export const build = (options) =>
  esbuild.build({ ...options, sourcemap: "inline", sourcesContent: true, sourceRoot: REPOSITORY_ROOT });
export * from "esbuild";
export default { ...esbuild, build };
