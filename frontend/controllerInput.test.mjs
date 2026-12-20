import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, test } from "node:test";

let createControllerInputHandler, windowsHandler;
async function handlerFor(platform) {
  const result = await build({
    entryPoints: [new URL("./controllerInput.ts", import.meta.url).pathname],
    bundle: true, format: "esm", platform: "node", write: false,
    define: { "navigator.platform": JSON.stringify(platform) },
  });
  return (await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`)).createControllerInputHandler;
}
before(async () => {
  createControllerInputHandler = await handlerFor("MacIntel");
  windowsHandler = await handlerFor("Win32");
});

function harness(profile = "zwift_ride", createInput = createControllerInputHandler) {
  let toggles = 0;
  let switches = 0;
  const input = createInput(() => { toggles++; }, () => { switches++; });
  return {
    get toggles() { return toggles; },
    get switches() { return switches; },
    button(button, pressed, generation = 1, visible = true) {
      input({ generation, profile, event: { kind: "button", button, pressed } }, visible);
    },
    cancel(generation) {
      input({ generation, profile, event: { kind: "cancel" } }, true);
    },
  };
}

test("a held button needs a release from the current generation after loss", () => {
  const h = harness();
  h.button("b", true);
  h.cancel(2);
  h.button("b", false, 1);
  h.button("b", true, 2);
  assert.equal(h.toggles, 1);
  h.button("b", false, 2);
  h.button("b", true, 1);
  assert.equal(h.toggles, 1);
  h.button("b", true, 2);
  assert.equal(h.toggles, 2);
});

test("a press in a hidden window stays ignored when that window becomes visible", () => {
  const h = harness();
  h.button("b", true, 1, false);
  h.button("b", true);
  h.button("b", false);
  assert.equal(h.toggles, 0);
  h.button("b", true);
  assert.equal(h.toggles, 1);
});

test("an unknown or absent profile cannot trigger ride actions", () => {
  for (const profile of [null, "future_controller"]) {
    const h = harness(profile);
    for (const button of ["b", "y", "right_up", "right_down"]) h.button(button, true);
    assert.equal(h.toggles, 0);
    assert.equal(h.switches, 0);
  }
});

const shifters = ["left_shift_up", "left_shift_down", "right_shift_up", "right_shift_down"];
for (const [profile, switchButton, pauseButton, windowsPause, unused] of [
  ["zwift_ride", "y", "b", "a", ["z", "dpad_up", "dpad_down", "dpad_left", "dpad_right"]],
  ["wahoo_virtual_bike", "right_up", "right_down", "left_steer", ["right_steer", "left_up", "left_down"]],
]) {
  test(`${profile} on macOS only pauses once per press and ignores the old controls`, () => {
    const h = harness(profile);
    for (const key of [windowsPause, ...unused, ...shifters]) {
      h.button(key, true);
      h.button(key, false);
    }
    assert.equal(h.toggles, 0);
    assert.equal(h.switches, 0);
    h.button(pauseButton, true);
    h.button(pauseButton, true);
    h.button(pauseButton, false);
    assert.equal(h.toggles, 1);
    h.button(pauseButton, true);
    assert.equal(h.toggles, 2);
    assert.equal(h.switches, 0);
  });

  test(`${profile} switches once per press across HUD creation, loss and return`, () => {
    let switches = 0;
    let pauses = 0;
    const pause = () => { pauses++; };
    const player = createControllerInputHandler(pause, () => { switches++; });
    const hud = createControllerInputHandler(pause);
    const send = (event, generation = 1) => {
      const message = { generation, profile, event };
      const showingHud = switches % 2 === 1;
      player(message, !showingHud);
      if (showingHud) hud(message, true);
    };
    const press = { kind: "button", button: switchButton, pressed: true };
    const release = { ...press, pressed: false };
    send(press);
    send(press);
    assert.equal(switches, 1);
    assert.equal(pauses, 0);
    send({ ...press, button: pauseButton });
    send({ ...release, button: pauseButton });
    assert.equal(pauses, 1);
    send({ kind: "cancel" }, 2);
    send(release, 1);
    send(press, 2);
    assert.equal(switches, 1);
    send(release, 2);
    send(press, 1);
    assert.equal(switches, 1);
    send(press, 2);
    send(press, 2);
    assert.equal(switches, 2);
    send(release, 2);
    send(press, 2);
    assert.equal(switches, 3);
    assert.equal(pauses, 1);
  });

  test(`${profile} on Windows keeps only ${windowsPause} for pause and resume`, () => {
    const h = harness(profile, windowsHandler);
    for (const key of [switchButton, pauseButton, ...unused, ...shifters]) {
      h.button(key, true);
      h.button(key, false);
    }
    assert.equal(h.toggles, 0);
    h.button(windowsPause, true);
    assert.equal(h.toggles, 1);
    assert.equal(h.switches, 0);
  });
}
