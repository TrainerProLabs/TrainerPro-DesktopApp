import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, test } from "node:test";

let lapTableRows;
before(async () => {
  const result = await build({
    entryPoints: [new URL("./lapTable.ts", import.meta.url).pathname],
    bundle: true, format: "esm", platform: "node", write: false,
  });
  ({ lapTableRows } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
});

const FTP_W = 250;
const GREEN = "#3fb950";
const BLUE = "#388bfd";

function segment(overrides = {}) {
  return {
    kind: "steady", label: "", note: null, duration_s: 600,
    start_pct: 90, end_pct: 90, cadence_rpm: null, ...overrides,
  };
}

const SEGMENTS = [
  segment({ kind: "ramp", label: "Warm-up", start_pct: 50, end_pct: 70 }),
  segment({ label: "Sweet spot", duration_s: 720, cadence_rpm: 90 }),
  segment({ kind: "freeride", label: "Free ride", start_pct: 0, end_pct: 0 }),
  segment({ label: "" }),
];

function result(overrides = {}) {
  return {
    workout_session_id: "ride-1", segment_index: 0, attempt: 1,
    planned_duration_s: 600, ridden_duration_s: 600,
    average_power_w: 152, average_cadence_rpm: 86, average_heart_rate_bpm: 118,
    skipped: false, ...overrides,
  };
}

function player(overrides = {}) {
  return {
    phase: "riding", workout_session_id: "ride-1", seg_idx: 1, seg_remaining_s: 462,
    intensity: 1, target_power_w: 225, target_cadence_rpm: 90,
    seg_average_power_w: 226, seg_average_cadence_rpm: 91, seg_average_heart_rate_bpm: 152,
    ...overrides,
  };
}

function rows(overrides = {}) {
  return lapTableRows({
    segments: SEGMENTS, results: [result()], player: player(), ftpW: FTP_W, ...overrides,
  });
}

test("finished attempts, then the current interval, then what is to come", () => {
  const table = rows();
  assert.deepEqual(table.map((r) => r.state), ["done", "current", "upcoming", "upcoming"]);
  assert.deepEqual(table.map((r) => r.name), ["Warm-up", "Sweet spot", "Free ride", "Interval 4"]);
});

test("a finished attempt shows its averages, heart rate included", () => {
  const [done] = rows();
  assert.equal(done.averagePowerW, 152);
  assert.equal(done.averageCadenceRpm, 86);
  assert.equal(done.averageHeartRateBpm, 118);
  assert.equal(done.duration, "10:00");
  assert.equal(done.powerColor, BLUE, "zone colour of the average");
});

test("the current row shows averages so far, not live readings", () => {
  const current = rows()[1];
  assert.equal(current.averagePowerW, 226);
  assert.equal(current.averageCadenceRpm, 91);
  assert.equal(current.averageHeartRateBpm, 152);
  assert.equal(current.target, "225");
  assert.equal(current.targetCadence, "90 rpm");
  assert.equal(current.intensityLabel, null);
});

test("upcoming rows carry the target only", () => {
  const upcoming = rows()[3];
  assert.equal(upcoming.target, "225");
  assert.equal(upcoming.averagePowerW, null);
  assert.equal(upcoming.averageHeartRateBpm, null);
  assert.equal(upcoming.powerColor, null);
});

test("a ramp reads start→end and an open interval reads open", () => {
  const table = rows();
  assert.equal(table[0].target, "125→175");
  assert.equal(table[2].target, "open");
});

test("a skipped attempt is tagged with ridden of planned time", () => {
  const skipped = rows({
    results: [result({ skipped: true, ridden_duration_s: 72, planned_duration_s: 180 })],
  })[0];
  assert.equal(skipped.skipped, true);
  assert.equal(skipped.duration, "1:12 of 3:00");
});

test("a re-ridden interval gets its own row with an ordinal, current row included", () => {
  const table = rows({
    results: [
      result({ segment_index: 1, skipped: true }),
      result({ segment_index: 1, attempt: 2 }),
    ],
  });
  assert.equal(table[0].attemptLabel, null);
  assert.equal(table[1].attemptLabel, "2nd");
  assert.equal(table[2].attemptLabel, "3rd", "riding it a third time");
});

test("missing heart rate stays null so the cell can show a dash", () => {
  const [done] = rows({ results: [result({ average_heart_rate_bpm: null })] });
  assert.equal(done.averageHeartRateBpm, null);
});

test("intensity moves the current target and is named", () => {
  const current = rows({ player: player({ intensity: 1.05, target_power_w: 236 }) })[1];
  assert.equal(current.target, "236");
  assert.equal(current.intensityLabel, "105 %");
  const upcoming = rows({ player: player({ intensity: 1.05, target_power_w: 236 }) })[3];
  assert.equal(upcoming.target, "225", "planned targets stay planned");
});

test("a current ramp scales both ends by intensity", () => {
  const current = rows({ results: [], player: player({ seg_idx: 0, intensity: 1.1, target_power_w: 140 }) })[0];
  assert.equal(current.target, "138→193");
  assert.equal(current.intensityLabel, "110 %");
});

test("an open current interval is not given an intensity label", () => {
  const current = rows({ player: player({ seg_idx: 2, intensity: 1.05, target_power_w: null, target_cadence_rpm: null }) })[1];
  assert.equal(current.target, "open");
  assert.equal(current.intensityLabel, null);
});

test("without an FTP, targets fall back to percentages and watts stay uncoloured", () => {
  const table = rows({ ftpW: null });
  assert.equal(table[3].target, "90%");
  assert.equal(table[0].powerColor, null);
});

test("a finished ride lists attempts only", () => {
  const table = rows({ player: player({ phase: "finished" }) });
  assert.deepEqual(table.map((r) => r.state), ["done"]);
});

test("the power colour follows the attempt's zone", () => {
  const [done] = rows({ results: [result({ average_power_w: 223 })] });
  assert.equal(done.powerColor, GREEN);
});
