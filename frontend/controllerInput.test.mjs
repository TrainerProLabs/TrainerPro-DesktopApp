import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, test } from "node:test";

let createControllerInputHandler;
before(async () => {
  const result = await build({ entryPoints: [new URL("./controllerInput.ts", import.meta.url).pathname], bundle: true, format: "esm", platform: "node", write: false });
  ({ createControllerInputHandler } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
});

function harness(profile = "zwift_ride") {
  const calls = [];
  let visible = true;
  const input = createControllerInputHandler({
    pauseResume: () => calls.push("pause"), visible: () => visible,
  });
  return { calls, hide: () => { visible = false; },
    button: (button, pressed, generation = 1) => input({ generation, profile, event: { kind: "button", button, pressed } }),
    cancel: (generation = 1) => input({ generation, profile, event: { kind: "cancel" } }),
  };
}

test("presets emit one action per press; all other buttons remain unassigned", () => {
  for (const [profile, pause, unassigned] of [
    ["zwift_ride", "a", ["y", "dpad_up", "dpad_down", "left_shift_up", "b"]],
    ["wahoo_virtual_bike", "left_steer", ["right_steer", "right_up", "right_down", "left_shift_up"]],
  ]) {
    const h = harness(profile);
    h.button(pause, true); h.button(pause, true); h.button(pause, false);
    for (const key of unassigned) { h.button(key, true); h.button(key, false); }
    assert.deepEqual(h.calls, ["pause"]);
  }
});

test("loss during a hold needs a fresh press, and stale generations are ignored", () => {
  const h = harness();
  h.button("a", true); h.cancel(2);
  h.button("a", false, 1); h.button("a", true, 2);
  assert.deepEqual(h.calls, ["pause"]);
  h.button("a", false, 2); h.button("a", true, 2);
  assert.deepEqual(h.calls, ["pause", "pause"]);
});

test("hidden Player ignores actions", () => {
  const h = harness(); h.hide(); h.button("a", true); h.button("a", false);
  assert.deepEqual(h.calls, []);
});

test("an unknown or absent profile cannot trigger Ride actions", () => {
  for (const profile of [null, "future_controller"]) {
    const h = harness(profile);
    h.button("a", true);
    assert.deepEqual(h.calls, []);
  }
});
