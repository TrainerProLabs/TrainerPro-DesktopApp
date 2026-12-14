import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, test } from "node:test";

let hudGridColumns, hudView;
before(async () => {
  const result = await build({
    entryPoints: [new URL("./miniHud.ts", import.meta.url).pathname],
    bundle: true, format: "esm", platform: "node", write: false,
  });
  ({ hudGridColumns, hudView } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
});

const AMBER = "#d29922";
const RED = "#f85149";
const GREEN = "#3fb950";

function player(overrides = {}) {
  return {
    phase: "riding",
    workout_session_id: "s",
    workout_definition_id: "d",
    scheduled_workout_id: null,
    workout_name: "Sweet Spot 3x10",
    workout_duration_s: 3600,
    seg_idx: 3,
    seg_remaining_s: 272,
    elapsed_s: 1828,
    ride_s: 1828,
    intensity: 1,
    target_power_w: 230,
    target_cadence_rpm: null,
    average_power_w: 210,
    normalized_power_w: 220,
    training_stress_score: 30,
    ef: null,
    kcal: 400,
    erg_enabled: true,
    ...overrides,
  };
}

function input(overrides = {}) {
  return {
    player: player(),
    measurement: { power_w: 240, cadence_rpm: 92, heart_rate_bpm: 152, power_smoothed_3s_w: 238 },
    ftpW: 250,
    segmentDurationS: 600,
    trainer: { role: "trainer", status: "connected", name: "KICKR" },
    hrm: { role: "hrm", status: "connected", name: "HRM-Dual" },
    summary: null,
    cue: null,
    error: null,
    showIntervalElapsed: false,
    nextSegment: { kind: "steady", label: "Recovery", note: null, duration_s: 300, start_pct: 56, end_pct: 56, cadence_rpm: null },
    segmentRepeat: null,
    doneHoldRemainingS: null,
    ...overrides,
  };
}

test("riding: four cells, zone colour on power only, bar hidden", () => {
  const v = hudView(input());
  assert.equal(v.mode, "riding");
  assert.deepEqual(v.cells.map((c) => c.value), ["238", "92", "152", "4:32"]);
  assert.deepEqual(v.cells.map((c) => c.label), ["watts · hold", "rpm", "bpm", "interval"]);
  assert.equal(v.cells[0].color, AMBER, "238 W at FTP 250 is Z4");
  assert.equal(v.cells[0].guidance, "hold", "238 is within 5 % of 230");
  assert.equal(v.cells[1].guidance, undefined, "no cadence target");
  assert.equal(v.barPinned, false);
  assert.equal(v.status, null);
  assert.ok(Math.abs(v.progress.fraction - (1 - 272 / 600)) < 1e-9);
  assert.equal(v.progress.color, AMBER, "progress takes the zone colour");
});

test("the watts cell says push, ease, or hold against the target", () => {
  const push = hudView(input({ measurement: { power_w: 212, cadence_rpm: 92, heart_rate_bpm: 148, power_smoothed_3s_w: 212 } }));
  assert.equal(push.cells[0].guidance, "up");
  assert.equal(push.cells[0].label, "watts · push");
  const ease = hudView(input({ measurement: { power_w: 251, cadence_rpm: 92, heart_rate_bpm: 156, power_smoothed_3s_w: 251 } }));
  assert.equal(ease.cells[0].guidance, "down");
  assert.equal(ease.cells[0].label, "watts · ease");
  // No reading, no advice.
  const none = hudView(input({ measurement: null }));
  assert.equal(none.cells[0].guidance, undefined);
  assert.equal(none.cells[0].label, "watts");
});

test("the rpm cell steers toward a cadence target the same way", () => {
  const slow = hudView(input({ player: player({ target_cadence_rpm: 90 }), measurement: { power_w: 238, cadence_rpm: 82, heart_rate_bpm: 152, power_smoothed_3s_w: 238 } }));
  assert.equal(slow.cells[1].guidance, "up");
  assert.equal(slow.cells[1].label, "rpm · spin up");
  const fast = hudView(input({ player: player({ target_cadence_rpm: 90 }), measurement: { power_w: 238, cadence_rpm: 97, heart_rate_bpm: 152, power_smoothed_3s_w: 238 } }));
  assert.equal(fast.cells[1].guidance, "down");
  assert.equal(fast.cells[1].label, "rpm · slow");
  const hold = hudView(input({ player: player({ target_cadence_rpm: 90 }) }));
  assert.equal(hold.cells[1].guidance, "hold");
  assert.equal(hold.cells[1].label, "rpm · hold");
});

test("intensity off 100 % shows only in the bar", () => {
  const v = hudView(input({ player: player({ intensity: 0.95, target_power_w: 219 }) }));
  assert.equal(v.intensityPct, 95);
  assert.equal(v.cells[0].label, "watts · ease", "238 against the adjusted 219");
});

test("ERG off keeps the glyph but says so; an open interval has no advice", () => {
  const off = hudView(input({ player: player({ erg_enabled: false }) }));
  assert.equal(off.cells[0].label, "watts · erg off");
  assert.equal(off.cells[0].labelColor, AMBER);
  assert.equal(off.cells[0].guidance, "hold", "steering by hand still wants the hint");
  assert.equal(off.ergEnabled, false);

  const open = hudView(input({ player: player({ target_power_w: null, target_cadence_rpm: 85 }) }));
  assert.equal(open.cells[0].guidance, undefined);
  assert.equal(open.cells[0].label, "watts · open");
  assert.equal(open.cells[1].label, "rpm · slow", "92 against 85");
  assert.equal(open.progress.dashed, true);
});

test("clicking the clock shows interval elapsed instead of remaining", () => {
  const v = hudView(input({ showIntervalElapsed: true }));
  assert.equal(v.cells[3].value, "5:28", "600 s interval, 272 s left");
  assert.equal(v.cells[3].label, "elapsed");
  // Without the interval's length there is nothing to count up from.
  const unknown = hudView(input({ showIntervalElapsed: true, segmentDurationS: null }));
  assert.equal(unknown.cells[3].value, "4:32");
  assert.equal(unknown.cells[3].label, "interval");
});

test("an interval clock of an hour or more turns compact to fit its cell", () => {
  const short = hudView(input({ player: player({ seg_remaining_s: 3599 }) }));
  assert.equal(short.cells[3].value, "59:59");
  assert.ok(!short.cells[3].compact);
  const long = hudView(input({ player: player({ seg_remaining_s: 3900 }) }));
  assert.equal(long.cells[3].value, "1:05:00");
  assert.equal(long.cells[3].compact, true);
  // Elapsed counts from the interval's length, so it turns compact on its own clock.
  const elapsed = hudView(
    input({ showIntervalElapsed: true, segmentDurationS: 7200, player: player({ seg_remaining_s: 3000 }) }),
  );
  assert.equal(elapsed.cells[3].value, "1:10:00");
  assert.equal(elapsed.cells[3].compact, true);
});

test("the interval clock turns amber inside the last five seconds", () => {
  const v = hudView(input({ player: player({ seg_remaining_s: 4 }) }));
  assert.equal(v.cells[3].value, "0:04");
  assert.equal(v.cells[3].color, AMBER);
  assert.equal(v.cells[3].label, "interval");
});

test("paused: sensors dim, label says paused, bar pinned, amber accent", () => {
  const v = hudView(input({ player: player({ phase: "paused" }) }));
  assert.equal(v.mode, "paused");
  assert.equal(v.paused, true);
  assert.equal(v.barPinned, true);
  assert.equal(v.accent, AMBER);
  assert.equal(v.cells[0].value, "–", "no live power while paused");
  assert.equal(v.cells[0].guidance, undefined);
  assert.equal(v.cells[0].dimmed, true);
  assert.equal(v.cells[3].label, "paused");
});

test("HRM lost touches only the bpm cell", () => {
  const v = hudView(input({ hrm: { role: "hrm", status: "reconnecting", name: "HRM-Dual" } }));
  assert.equal(v.mode, "riding");
  assert.equal(v.cells[2].value, "–");
  assert.equal(v.cells[2].label, "hrm lost");
  assert.equal(v.cells[2].fault, true);
  assert.equal(v.cells[2].labelColor, RED);
  assert.equal(v.cells[0].value, "238");
  assert.equal(v.barPinned, false);
});

test("no HRM paired is not a fault", () => {
  const v = hudView(input({ hrm: { role: "hrm", status: "disconnected", name: null }, measurement: { power_w: 240, cadence_rpm: 92, heart_rate_bpm: null, power_smoothed_3s_w: 238 } }));
  assert.equal(v.cells[2].value, "–");
  assert.equal(v.cells[2].label, "bpm");
  assert.equal(v.cells[2].fault, undefined);
});

test("trainer reconnecting: red accent, status line, bar pinned, paused label", () => {
  const v = hudView(input({
    player: player({ phase: "paused" }),
    trainer: { role: "trainer", status: "reconnecting", name: "KICKR" },
  }));
  assert.equal(v.mode, "reconnecting");
  assert.equal(v.accent, RED);
  assert.equal(v.barPinned, true);
  assert.equal(v.cells[0].label, "trainer");
  assert.equal(v.cells[0].fault, true);
  assert.equal(v.cells[3].label, "paused");
  assert.match(v.status.text, /Reconnecting to KICKR/);
  assert.equal(v.progress.color, RED);
});

test("a cue goes to the caption and leaves the bar to the controls and errors", () => {
  const cue = hudView(input({ cue: "Hold steady" }));
  assert.equal(cue.caption, "Hold steady");
  assert.equal(cue.status, null);
  assert.equal(cue.barPinned, false);
  const err = hudView(input({ cue: "Hold steady", error: "Command failed" }));
  assert.equal(err.caption, "Hold steady");
  assert.equal(err.status.text, "Command failed");
  assert.equal(err.status.color, RED);
  assert.equal(hudView(input()).caption, null);
});

test("the strip always shows the interval's target", () => {
  const v = hudView(input({ player: player({ target_cadence_rpm: 90 }) }));
  assert.equal(v.strip.target, "230 W · 90 rpm");
  assert.equal(v.strip.targetColor, "#e6edf3");
  assert.equal(v.strip.next, null, "no preview mid-interval");
  assert.equal(hudView(input()).strip.target, "230 W", "no cadence target, no rpm");
});

test("the strip's target is the runtime's, intensity included", () => {
  assert.equal(hudView(input({ player: player({ intensity: 0.95, target_power_w: 219 }) })).strip.target, "219 W");
  assert.equal(hudView(input({ player: player({ intensity: 1.05, target_power_w: 242 }) })).strip.target, "242 W");
});

test("an open interval reads open; ERG off turns the target amber", () => {
  const open = hudView(input({ player: player({ target_power_w: null, target_cadence_rpm: 85 }) }));
  assert.equal(open.strip.target, "open · 85 rpm");
  const ergOff = hudView(input({ player: player({ erg_enabled: false }) }));
  assert.equal(ergOff.strip.target, "230 W");
  assert.equal(ergOff.strip.targetColor, AMBER);
});

test("the next target shows only in the interval's last five seconds", () => {
  assert.equal(hudView(input({ player: player({ seg_remaining_s: 6 }) })).strip.next, null);
  assert.equal(hudView(input({ player: player({ seg_remaining_s: 5 }) })).strip.next, "next 140 W");
  assert.equal(
    hudView(input({ player: player({ seg_remaining_s: 5, intensity: 1.1 }) })).strip.next,
    "next 154 W",
    "at the current intensity",
  );
});

test("the next preview: open, last interval, no FTP, not while paused", () => {
  const ending = player({ seg_remaining_s: 3 });
  const freeride = { kind: "freeride", label: "", note: null, duration_s: 600, start_pct: 0, end_pct: 0, cadence_rpm: null };
  assert.equal(hudView(input({ player: ending, nextSegment: freeride })).strip.next, "next open");
  assert.equal(hudView(input({ player: ending, nextSegment: null })).strip.next, null, "last interval");
  assert.equal(hudView(input({ player: ending, ftpW: null })).strip.next, null, "no FTP to scale by");
  assert.equal(hudView(input({ player: player({ seg_remaining_s: 3, phase: "paused" }) })).strip.next, null);
});

test("inside a repeat the strip shows the rep count; outside it shows none", () => {
  const rep3of9 = { block_index: 0, rep_number: 3, rep_count: 9 };
  assert.deepEqual(hudView(input({ segmentRepeat: rep3of9 })).strip.rep, { number: 3, count: 9 });
  assert.equal(hudView(input()).strip.rep, null);
  assert.deepEqual(
    hudView(input({ segmentRepeat: rep3of9, player: player({ phase: "paused" }) })).strip.rep,
    { number: 3, count: 9 },
    "paused riders still see where they are",
  );
});

test("in the last five seconds the next target replaces the rep count", () => {
  const rep = { block_index: 0, rep_number: 9, rep_count: 9 };
  const atSix = hudView(input({ segmentRepeat: rep, player: player({ seg_remaining_s: 6 }) })).strip;
  assert.deepEqual([atSix.next, atSix.rep], [null, { number: 9, count: 9 }]);
  const atFive = hudView(input({ segmentRepeat: rep, player: player({ seg_remaining_s: 5 }) })).strip;
  assert.deepEqual([atFive.next, atFive.rep], ["next 140 W", null]);
  const last = hudView(input({ segmentRepeat: rep, nextSegment: null, player: player({ seg_remaining_s: 3 }) })).strip;
  assert.deepEqual([last.next, last.rep], [null, { number: 9, count: 9 }], "nothing next: the rep stays");
});

test("before the start the strip waits for a target instead of saying open", () => {
  const v = hudView(input({ player: player({ phase: "ready", target_power_w: null }) }));
  assert.equal(v.strip.target, "–");
});

test("finished but not yet recorded: live totals, green, no summary promised yet", () => {
  const v = hudView(input({ player: player({ phase: "finished" }), doneHoldRemainingS: 3 }));
  assert.equal(v.mode, "done");
  assert.equal(v.strip, null);
  assert.equal(v.accent, GREEN);
  assert.equal(v.barPinned, true);
  assert.deepEqual(v.cells.map((c) => c.value), ["210", "220", "30:28", "30"]);
  assert.equal(v.status.text, "Workout complete");
  assert.equal(v.caption, null);
});

test("done: totals replace the live cells and the bar pins green", () => {
  const summary = {
    activity_id: "a", scheduled_workout_id: null, workout_name: "Sweet Spot 3x10",
    started_at_unix_ms: 0, elapsed_s: 3600, timer_s: 3590, average_power_w: 212,
    max_power_w: 300, normalized_power_w: 224, intensity_factor: 0.9,
    training_stress_score: 54.8, average_heart_rate_bpm: 147, max_heart_rate_bpm: 170,
    work_kj: 760, completed_pct: 100, fit_path: "/x.fit", activity_segments: [],
  };
  const v = hudView(input({ player: null, summary }));
  assert.equal(v.mode, "done");
  assert.equal(v.strip, null);
  assert.equal(v.accent, GREEN);
  assert.equal(v.barPinned, true);
  assert.deepEqual(v.cells.map((c) => c.value), ["212", "224", "59:50", "147", "55"]);
  assert.equal(v.cells[4].label, "tss · done");
  assert.equal(v.status.text, "Workout complete");
  assert.equal(v.status.color, GREEN);
  const counting = hudView(input({ player: null, summary, doneHoldRemainingS: 3 }));
  assert.equal(counting.status.text, "Workout complete · summary in 3 s");
});

test("a ride time of an hour or more turns compact in a wider column", () => {
  const recorded = (timer_s) => hudView(input({
    player: null,
    summary: { timer_s, average_power_w: 195, normalized_power_w: 196, average_heart_rate_bpm: 109, training_stress_score: 51.7 },
  }));
  const short = recorded(3599);
  assert.equal(short.cells[2].value, "59:59");
  assert.ok(!short.cells[2].compact);
  const long = recorded(4506);
  assert.equal(long.cells[2].value, "1:15:06");
  assert.equal(long.cells[2].compact, true);
  assert.equal(
    hudGridColumns(long.cells),
    "minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1.5fr) minmax(0, 1fr) minmax(0, 1fr)",
  );
  // The totals shown until the activity is recorded follow the same rule.
  const finished = hudView(input({ player: player({ phase: "finished", ride_s: 4506 }) }));
  assert.equal(finished.cells[2].value, "1:15:06");
  assert.equal(finished.cells[2].compact, true);
  // The live cells keep equal shares.
  assert.equal(hudGridColumns(hudView(input()).cells), Array(4).fill("minmax(0, 1fr)").join(" "));
});

test("no ride loaded", () => {
  const v = hudView(input({ player: null }));
  assert.equal(v.mode, "empty");
  assert.equal(v.cells.length, 0);
  assert.equal(v.strip, null);
  assert.equal(v.status.text, "No ride loaded");
});
