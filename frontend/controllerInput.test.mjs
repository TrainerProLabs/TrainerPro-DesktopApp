import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, test } from "node:test";

let createControllerInputHandler;
before(async () => {
  const result = await build({
    entryPoints: [new URL("./controllerInput.ts", import.meta.url).pathname],
    bundle: true, format: "esm", platform: "node", write: false,
  });
  ({ createControllerInputHandler } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
});

function harness(profile = "zwift_ride") {
  let toggles = 0;
  const input = createControllerInputHandler(() => { toggles++; });
  return {
    get toggles() { return toggles; },
    button(button, pressed, generation = 1, visible = true) {
      input({ generation, profile, event: { kind: "button", button, pressed } }, visible);
    },
    cancel(generation) {
      input({ generation, profile, event: { kind: "cancel" } }, true);
    },
  };
}

test("only Ride A and Wahoo left steering toggle pause, once per press", () => {
  for (const [profile, pause, unassigned] of [
    ["zwift_ride", "a", ["y", "dpad_up", "dpad_down", "left_shift_up", "b"]],
    ["wahoo_virtual_bike", "left_steer", ["right_steer", "right_up", "right_down", "left_shift_up"]],
  ]) {
    const h = harness(profile);
    for (const key of unassigned) {
      h.button(key, true);
      h.button(key, false);
    }
    assert.equal(h.toggles, 0);
    h.button(pause, true);
    assert.equal(h.toggles, 1);
    h.button(pause, true);
    h.button(pause, false);
    assert.equal(h.toggles, 1);
    h.button(pause, true);
    assert.equal(h.toggles, 2);
  }
});

test("a held button needs a release from the current generation after loss", () => {
  const h = harness();
  h.button("a", true);
  h.cancel(2);
  h.button("a", false, 1);
  h.button("a", true, 2);
  assert.equal(h.toggles, 1);
  h.button("a", false, 2);
  h.button("a", true, 1);
  assert.equal(h.toggles, 1);
  h.button("a", true, 2);
  assert.equal(h.toggles, 2);
});

test("a press in a hidden window stays ignored when that window becomes visible", () => {
  const h = harness();
  h.button("a", true, 1, false);
  h.button("a", true);
  h.button("a", false);
  assert.equal(h.toggles, 0);
  h.button("a", true);
  assert.equal(h.toggles, 1);
});

test("an unknown or absent profile cannot trigger ride actions", () => {
  for (const profile of [null, "future_controller"]) {
    const h = harness(profile);
    h.button("a", true);
    h.button("left_steer", true);
    assert.equal(h.toggles, 0);
  }
});
