// Vite as the frontend tests see it under coverage: transformWithEsbuild
// returns code with an inline source map pointing at the original file.
import * as vite from "vite";

export * from "vite";
export const transformWithEsbuild = (code, filename, options, inMap) =>
  vite.transformWithEsbuild(code, filename, { ...options, sourcemap: "inline", sourcesContent: true }, inMap);
