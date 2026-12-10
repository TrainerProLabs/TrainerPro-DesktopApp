import assert from "node:assert/strict";
import { webcrypto } from "node:crypto";
import { build } from "esbuild";
import { before, test } from "node:test";

let HarnessSignIn;
let hooks;
let ipc;
before(async () => {
  const result = await build({
    stdin: {
      contents: `export { default as HarnessSignIn } from "./components/provider-auth/HarnessSignIn";
        export * as hooks from "react";
        export { ipc } from "./ipc";`,
      resolveDir: new URL(".", import.meta.url).pathname,
    },
    bundle: true, format: "esm", platform: "node", write: false,
    jsx: "automatic",
    plugins: [{
      name: "sign-in-boundaries",
      setup(build) {
        build.onResolve({ filter: /^react$/ }, () => ({ path: "react", namespace: "test" }));
        build.onResolve({ filter: /^react\/jsx-runtime$/ }, () => ({ path: "jsx", namespace: "test" }));
        build.onResolve({ filter: /\/ipc$|^\.\/ipc$/ }, () => ({ path: "ipc", namespace: "test" }));
        build.onLoad({ filter: /.*/, namespace: "test" }, ({ path }) => ({ contents: path === "ipc"
          ? "export const ipc = {};"
          : path === "jsx"
          ? "export function jsx(type, props) { return { type, props }; } export const jsxs = jsx;"
          : `let slots = [], cursor = 0;
            export function reset() { slots = []; cursor = 0; }
            export function render(component, props) { cursor = 0; return component(props); }
            export function useState(initial) {
              const index = cursor++;
              if (!(index in slots)) slots[index] = initial;
              return [slots[index], value => { slots[index] = value; }];
            }
            export function useRef(initial) {
              const index = cursor++;
              return slots[index] ??= { current: initial };
            }
            export function useEffect() {}`,
        }));
      },
    }],
  });
  ({ HarnessSignIn, hooks, ipc } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
});

function elements(tree, predicate) {
  if (!tree || typeof tree !== "object") return [];
  return [
    ...(predicate(tree) ? [tree] : []),
    ...[tree.props?.children].flat().flatMap(child => elements(child, predicate)),
  ];
}

async function withCrypto(t, crypto, action) {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, "crypto");
  Object.defineProperty(globalThis, "crypto", { configurable: true, value: crypto });
  t.after(() => descriptor
    ? Object.defineProperty(globalThis, "crypto", descriptor)
    : delete globalThis.crypto);
  hooks.reset();
  let connected = 0;
  const props = { disabled: false, onConnected: async () => { connected++; } };
  const render = () => hooks.render(HarnessSignIn, props);
  const button = () => elements(render(), item => item.type === "button")[0];
  const click = async () => { button().props.onClick(); await new Promise(setImmediate); };
  await action({ render, button, click, connected: () => connected });
}

test("Harness sign-in uses its own commands and cancels the matching attempt", async (t) => {
  const id = "0d6f2a3e-5b7c-4e1d-9a2b-3c4d5e6f7a8b";
  await withCrypto(t, { randomUUID: () => id }, async ({ render, button, click, connected }) => {
    let finish;
    ipc.connectHarness = (attemptId) => {
      assert.equal(attemptId, id);
      return new Promise(resolve => { finish = resolve; });
    };
    ipc.cancelHarnessSignIn = async (attemptId) => {
      assert.equal(attemptId, id);
      finish({ status: "cancelled" });
    };
    assert.equal(button().props.children, "Sign in to Harness");
    await click();
    assert.equal(button().props.disabled, true);
    assert.equal(elements(render(), item => item.props.role === "status")[0].props.children, "Complete sign-in in your browser.");
    elements(render(), item => item.type === "button")[1].props.onClick();
    await new Promise(setImmediate);
    assert.equal(button().props.disabled, false);
    assert.equal(connected(), 0);
  });
});

test("Harness sign-in reports failures and connects on retry", async (t) => {
  await withCrypto(t, { randomUUID: () => "0d6f2a3e-5b7c-4e1d-9a2b-3c4d5e6f7a8b" }, async ({ render, click, connected }) => {
    ipc.connectHarness = async () => { throw { code: "harness_network", message: "Could not reach Harness." }; };
    await click();
    assert.equal(elements(render(), item => item.props.role === "alert")[0].props.children, "Could not reach Harness.");
    ipc.connectHarness = async () => ({ status: "connected" });
    await click();
    assert.equal(connected(), 1);
    assert.equal(elements(render(), item => item.props.role === "alert").length, 0);
  });
});
