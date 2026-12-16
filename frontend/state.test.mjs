import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, beforeEach, mock, test } from "node:test";

// The store's only boundary is Tauri IPC: commands go out through `invoke`,
// runtime state comes in through `listen`. Both are replaced by an in-memory
// bus so tests emit backend events and see which commands the store sends.
const bus = { listeners: {}, handlers: {}, calls: [] };
globalThis.__tauriTestBus = bus;

const INFO_TOAST_MS = 6000;
const ERROR_TOAST_MS = 15000;
const AUTO_PAUSE_CORRELATION_MS = 2000;
const MS_PER_SECOND = 1000;

let playerActions;
let useStore;
let wireEvents;
let initialState;
before(async () => {
  const result = await build({
    stdin: {
      contents: `export { useStore, wireEvents } from "./state.ts";
        export { playerActions } from "./screens/Player.actions.ts";`,
      resolveDir: new URL(".", import.meta.url).pathname,
    },
    bundle: true, format: "esm", platform: "node", write: false,
    plugins: [{
      name: "tauri-ipc-bus",
      setup(build) {
        build.onResolve({ filter: /^@tauri-apps\/api\// }, () => ({ path: "tauri", namespace: "test" }));
        build.onLoad({ filter: /.*/, namespace: "test" }, () => ({
          contents: `const bus = globalThis.__tauriTestBus;
            export async function listen(event, handler) {
              (bus.listeners[event] ??= []).push(handler);
              return () => {};
            }
            export async function invoke(cmd, args) {
              bus.calls.push(cmd);
              const handler = bus.handlers[cmd];
              return handler ? handler(args) : null;
            }`,
        }));
      },
    }],
  });
  ({ playerActions, useStore, wireEvents } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
  await wireEvents();
  initialState = useStore.getState();
});

beforeEach(() => {
  useStore.setState(initialState, true);
  bus.handlers = {};
  bus.calls = [];
});

function emit(event, payload) {
  for (const handler of bus.listeners[event] ?? []) handler({ event, payload });
}

/** Let the store's fire-and-forget refreshes resolve. */
const settle = () => new Promise((resolve) => setImmediate(resolve));

function player(overrides = {}) {
  return {
    phase: "riding",
    workout_session_id: "session-1",
    workout_definition_id: "workout-1",
    scheduled_workout_id: null,
    workout_name: "Short ride",
    workout_duration_s: 6,
    seg_idx: 0,
    seg_remaining_s: 3,
    elapsed_s: 0,
    ride_s: 0,
    intensity: 1,
    target_power_w: 150,
    target_cadence_rpm: null,
    seg_average_power_w: null,
    seg_average_cadence_rpm: null,
    seg_average_heart_rate_bpm: null,
    average_power_w: null,
    normalized_power_w: null,
    training_stress_score: null,
    ef: null,
    kcal: null,
    erg_enabled: true,
    ...overrides,
  };
}

test("a device status lands on its own role and refreshes the device list", async () => {
  const devices = [{ role: "hrm", connected: true }];
  bus.handlers.get_device_state = () => devices;

  emit("device_status", { role: "hrm", status: "connected", name: "Strap" });
  await settle();

  const { deviceStatus } = useStore.getState();
  assert.deepEqual(deviceStatus.hrm, { role: "hrm", status: "connected", name: "Strap" });
  assert.equal(deviceStatus.trainer, null);
  assert.equal(deviceStatus.controller, null);
  assert.deepEqual(useStore.getState().devices, devices);
});

test("measurements are kept per device role, and the player's separately", () => {
  emit("device_measurement", { role: "trainer", power_w: 180 });
  emit("device_measurement", { role: "hrm", heart_rate_bpm: 140 });
  emit("player_measurement", { power_w: 182, power_smoothed_3s_w: 179 });

  const state = useStore.getState();
  assert.equal(state.deviceMeasurement.trainer.power_w, 180);
  assert.equal(state.deviceMeasurement.hrm.heart_rate_bpm, 140);
  assert.equal(state.measurement.power_smoothed_3s_w, 179);
});

test("scan results arrive once per device and the scan ends on scan_done", () => {
  useStore.setState({ scanning: true });
  const trainer = { platform_id: "sim-trainer", name: "KICKR", rssi: null, role: "trainer" };
  emit("scan_result", trainer);
  emit("scan_result", trainer);
  emit("scan_result", { platform_id: "sim-hrm", name: "HRM", rssi: null, role: "hrm" });
  assert.equal(useStore.getState().scanResults.length, 2);

  emit("scan_done", null);
  assert.equal(useStore.getState().scanning, false);
});

test("player state and ride samples follow the runtime", () => {
  emit("player_state", player({ elapsed_s: 2 }));
  emit("ride_sample", { t_s: 1, power_w: 150, cadence_rpm: 90 });
  emit("ride_sample", { t_s: 2, power_w: 152, cadence_rpm: 91 });

  const state = useStore.getState();
  assert.equal(state.player.elapsed_s, 2);
  assert.equal(state.rideTimeline.sessionId, "session-1");
  assert.equal(state.rideTrace.length, 2);
});

test("a recorded activity opens the summary, clears the ride and refreshes lists", async () => {
  useStore.setState({ screen: "player" });
  emit("player_state", player());
  emit("ride_sample", { t_s: 1, power_w: 150, cadence_rpm: 90 });
  bus.handlers.list_activities = () => [{ id: "activity-1" }];
  bus.handlers.list_next_up = () => [];

  emit("activity_recorded", { activity_id: "activity-1", workout_name: "Short ride" });
  await settle();

  const state = useStore.getState();
  assert.equal(state.screen, "summary");
  assert.equal(state.summary.activity_id, "activity-1");
  assert.equal(state.player, null);
  assert.deepEqual(state.rideTrace, []);
  assert.deepEqual(state.activities, [{ id: "activity-1" }]);
  for (const command of ["clear_ride", "list_activities", "list_next_up"]) {
    assert.ok(bus.calls.includes(command), `${command} not sent: ${bus.calls}`);
  }
});

test("a trainer lost during the rider's own pause toasts, and so does its return", (t) => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"] });
  emit("device_status", { role: "trainer", status: "connected", name: "KICKR" });
  emit("player_state", player());
  emit("player_state", player({ phase: "paused" }));
  t.mock.timers.tick(AUTO_PAUSE_CORRELATION_MS + 1);

  emit("device_status", { role: "trainer", status: "reconnecting", name: "KICKR" });
  emit("device_status", { role: "trainer", status: "connected", name: "KICKR" });

  assert.deepEqual(
    useStore.getState().toasts.map((toast) => [toast.level, toast.message]),
    [["warn", "Trainer disconnected"], ["info", "Trainer reconnected"]],
  );
});

test("a trainer loss that auto-paused the ride leaves the toast to the runtime", (t) => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"] });
  emit("device_status", { role: "trainer", status: "connected", name: "KICKR" });
  emit("player_state", player());
  emit("player_state", player({ phase: "paused" }));
  emit("device_status", { role: "trainer", status: "reconnecting", name: "KICKR" });

  assert.deepEqual(useStore.getState().toasts, []);
});

test("backend toasts show and clear after their level's display time", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  emit("toast", { level: "warn", message: "Paused: trainer disconnected. Reconnecting…" });
  emit("toast", { level: "error", message: "Scan failed" });
  assert.equal(useStore.getState().toasts.length, 2);

  t.mock.timers.tick(INFO_TOAST_MS);
  assert.deepEqual(useStore.getState().toasts.map((toast) => toast.message), ["Scan failed"]);
  t.mock.timers.tick(ERROR_TOAST_MS - INFO_TOAST_MS);
  assert.deepEqual(useStore.getState().toasts, []);
});

test("a workout text cue stays up for its own duration", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const cueDurationS = 3;
  emit("text_event", { message: "Spin it out", duration_s: cueDurationS });
  t.mock.timers.tick(cueDurationS * MS_PER_SECOND - 1);
  assert.equal(useStore.getState().toasts.length, 1);
  t.mock.timers.tick(1);
  assert.deepEqual(useStore.getState().toasts, []);
});

test("provider connections load, and a failure keeps its message", async () => {
  const connections = [{ provider: { id: "garmin" }, state: "connected" }];
  bus.handlers.list_provider_connections = () => connections;
  assert.deepEqual(await useStore.getState().refreshProviderConnections(), connections);
  assert.deepEqual(useStore.getState().providerConnections, connections);

  bus.handlers.list_provider_connections = () => {
    throw { code: "unavailable", message: "Keychain locked" };
  };
  await assert.rejects(useStore.getState().refreshProviderConnections());
  assert.equal(useStore.getState().providerConnectionsError, "Keychain locked");
  assert.deepEqual(useStore.getState().providerConnections, connections);
});

test("Next Up reports loading, then its items or the error", async () => {
  let resolveNextUp;
  bus.handlers.list_next_up = () => new Promise((resolve) => { resolveNextUp = resolve; });
  const refreshing = useStore.getState().refreshNextUp();
  assert.equal(useStore.getState().nextUpStatus, "loading");
  resolveNextUp([{ kind: "scheduled" }]);
  await refreshing;
  assert.equal(useStore.getState().nextUpStatus, "ready");

  bus.handlers.list_next_up = () => {
    throw { code: "database", message: "disk full" };
  };
  await useStore.getState().refreshNextUp();
  assert.equal(useStore.getState().nextUpStatus, "error");
  assert.equal(useStore.getState().nextUpError, "disk full");
});

const SAVED_SETTINGS = {
  record_distance: true,
  cadence_nag: { enabled: true, limit_unit: "percent", below_target_pct: 8 },
};

test("the Player's nagger switch takes effect before the backend answers and changes nothing else", async () => {
  useStore.setState({ settings: SAVED_SETTINGS });
  let sent;
  let answer;
  bus.handlers.update_settings = (args) => {
    sent = args.settings;
    return new Promise((resolve) => { answer = resolve; });
  };
  const switched = playerActions.setCadenceNagEnabled(false);
  const expected = {
    ...SAVED_SETTINGS, cadence_nag: { ...SAVED_SETTINGS.cadence_nag, enabled: false },
  };
  assert.deepEqual(useStore.getState().settings, expected, "a nag must stop at once");
  assert.deepEqual(sent, expected);
  answer(expected);
  await switched;
  assert.deepEqual(useStore.getState().settings, expected);
});

test("a nagger switch that cannot be saved goes back and tells the rider", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] }); // the toast's own dismissal
  useStore.setState({ settings: SAVED_SETTINGS });
  bus.handlers.update_settings = () => Promise.reject({ code: "db", message: "disk full" });
  bus.handlers.get_settings = () => SAVED_SETTINGS;
  await assert.rejects(playerActions.setCadenceNagEnabled(false));
  assert.deepEqual(useStore.getState().settings, SAVED_SETTINGS);
  assert.match(useStore.getState().toasts.at(-1).message, /disk full/);
});
