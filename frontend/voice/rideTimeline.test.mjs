import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { before, test } from "node:test";
import { transformWithEsbuild } from "vite";

let appendWorkoutSegmentResult;
let createRideTimelineState;
let observePlayerState;
let observeTrainerStatus;

async function loadTypeScriptModule(relativePath) {
  const sourceUrl = new URL(relativePath, import.meta.url);
  const source = await readFile(sourceUrl, "utf8");
  const transformed = await transformWithEsbuild(source, sourceUrl.pathname, {
    format: "esm",
    loader: "ts",
    target: "es2021",
  });
  const moduleUrl = `data:text/javascript;base64,${Buffer.from(transformed.code).toString("base64")}`;
  return import(moduleUrl);
}

before(async () => {
  ({
    appendWorkoutSegmentResult,
    createRideTimelineState,
    observePlayerState,
    observeTrainerStatus,
  } = await loadTypeScriptModule("../rideTimeline.ts"));
});

function player(phase, session = "ride-1") {
  return { phase, workout_session_id: session };
}

function segmentResult(session = "ride-1", index = 0) {
  return { workout_session_id: session, segment_index: index, attempt: 1 };
}

test("trainer loss and the auto-pause leave notifying to the runtime; recovery notifies once", () => {
  let state = observePlayerState(createRideTimelineState(player("ready")), player("riding"));
  state = observeTrainerStatus(state, player("riding"), "connected").state;

  let update = observeTrainerStatus(state, player("riding"), "reconnecting");
  assert.equal(update.notice, null, "the runtime toasts the loss and pause");
  update = observeTrainerStatus(update.state, player("riding"), "disconnected");
  assert.equal(update.notice, null, "still the same loss");

  const paused = observePlayerState(update.state, player("paused"));
  update = observeTrainerStatus(paused, player("paused"), "connected");
  assert.deepEqual(update.notice, { level: "info", message: "Trainer reconnected" });

  update = observeTrainerStatus(update.state, player("paused"), "connected");
  assert.equal(update.notice, null, "only once");
});

test("a loss during the rider's own pause is announced, since the runtime does not", () => {
  let state = observePlayerState(createRideTimelineState(player("ready")), player("riding"), 0);
  state = observeTrainerStatus(state, player("riding"), "connected", 0).state;
  state = observePlayerState(state, player("paused"), 1_000);

  const update = observeTrainerStatus(state, player("paused"), "reconnecting", 60_000);
  assert.deepEqual(update.notice, { level: "warn", message: "Trainer disconnected" });
  const back = observeTrainerStatus(update.state, player("paused"), "connected", 70_000);
  assert.deepEqual(back.notice, { level: "info", message: "Trainer reconnected" });
});

test("an auto-pause seen before the trainer status is not announced twice", () => {
  let state = observePlayerState(createRideTimelineState(player("ready")), player("riding"), 0);
  state = observeTrainerStatus(state, player("riding"), "connected", 0).state;
  state = observePlayerState(state, player("paused"), 10_000);

  const update = observeTrainerStatus(state, player("paused"), "reconnecting", 10_050);
  assert.equal(update.notice, null, "the runtime toasted this pause");
});

test("trainer status outside a ride raises no notice", () => {
  const state = createRideTimelineState();
  const update = observeTrainerStatus(state, player("ready"), "disconnected");
  assert.equal(update.notice, null);
  assert.equal(update.state.lastTrainerStatus, "disconnected");
});

test("segment results collect for the current session only", () => {
  let state = createRideTimelineState(player("riding"));
  state = appendWorkoutSegmentResult(state, segmentResult("ride-1", 0));
  state = appendWorkoutSegmentResult(state, segmentResult("other-ride", 1));
  state = appendWorkoutSegmentResult(state, segmentResult("ride-1", 1));
  assert.deepEqual(state.results.map((r) => r.segment_index), [0, 1]);
});

test("a new session starts with no results", () => {
  let state = createRideTimelineState(player("riding"));
  state = appendWorkoutSegmentResult(state, segmentResult());
  state = observePlayerState(state, player("ready", "ride-2"));
  assert.equal(state.sessionId, "ride-2");
  assert.deepEqual(state.results, []);
});
