import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, test } from "node:test";

let lapTableRows;
let lapTableEntries;
before(async () => {
  const result = await build({
    entryPoints: [new URL("./lapTable.ts", import.meta.url).pathname],
    bundle: true, format: "esm", platform: "node", write: false,
  });
  ({ lapTableRows, lapTableEntries } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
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

// Warm-up, 4 × [Interval 1:30, Recovery 2:00], cool-down.
const REP_COUNT = 4;
const REPEATS = [
  segment({ kind: "ramp", label: "Warm-up", start_pct: 50, end_pct: 70, duration_s: 600, repeat: null }),
  ...Array.from({ length: REP_COUNT }, (_, i) => [
    segment({ label: "Interval", duration_s: 90, start_pct: 120, end_pct: 120,
      repeat: { block_index: 0, rep_number: i + 1, rep_count: REP_COUNT } }),
    segment({ label: "Recovery", duration_s: 120, start_pct: 50, end_pct: 50,
      repeat: { block_index: 0, rep_number: i + 1, rep_count: REP_COUNT } }),
  ]).flat(),
  segment({ kind: "ramp", label: "Cool-down", start_pct: 60, end_pct: 40, duration_s: 480, repeat: null }),
];

function doneThrough(last, overrides = {}) {
  return Array.from({ length: last + 1 }, (_, i) => result({ segment_index: i, ...(overrides[i] ?? {}) }));
}

function entries({ results, seg_idx, expanded, segments = REPEATS }) {
  return lapTableEntries(
    { segments, results, player: player({ seg_idx, seg_remaining_s: 40 }), ftpW: FTP_W },
    new Set(expanded ?? []),
  );
}

function shape(list) {
  return list.map((e) => (e.kind === "row" ? `${e.row.state}:${e.row.segmentIndex}` : `${e.kind}:${e.label ?? e.name}`));
}

test("the block folds around the rep being ridden", () => {
  const list = entries({
    results: doneThrough(4, {
      1: { ridden_duration_s: 90, average_power_w: 300 },
      3: { ridden_duration_s: 60, average_power_w: 290 },
    }),
    seg_idx: 5,
  });
  assert.deepEqual(shape(list), [
    "done:0",
    "block:4 × Interval + Recovery",
    "fold:Reps 1–2 done",
    "current:5",
    "upcoming:6",
    "fold:Rep 4 to go",
    "upcoming:9",
  ]);
  const [, header, before, , , after] = list;
  assert.equal(header.progress, "rep 3 of 4");
  assert.deepEqual(header.reps, ["done", "done", "current", "upcoming"]);
  assert.equal(before.detail, "avg interval 296 W", "interval averages weighted by ridden time");
  assert.equal(before.state, "done");
  assert.equal(after.detail, "3:30");
});

test("in a rep's recovery its finished interval stays in view", () => {
  assert.deepEqual(shape(entries({ results: doneThrough(5), seg_idx: 6 })).slice(3, 5), ["done:5", "current:6"]);
});

test("an expanded fold lists its rows after it", () => {
  const list = entries({ results: doneThrough(4), seg_idx: 5, expanded: ["fold-0-before"] });
  assert.deepEqual(shape(list).slice(2, 7), ["fold:Reps 1–2 done", "done:1", "done:2", "done:3", "done:4"]);
  assert.equal(list[2].expanded, true);
});

test("a skipped attempt in a folded rep keeps its tag when expanded", () => {
  const list = entries({
    results: doneThrough(4, { 2: { skipped: true, ridden_duration_s: 30, planned_duration_s: 120 } }),
    seg_idx: 5,
    expanded: ["fold-0-before"],
  });
  const skipped = list.find((e) => e.kind === "row" && e.row.segmentIndex === 2).row;
  assert.equal(skipped.skipped, true);
  assert.equal(skipped.duration, "0:30 of 2:00");
});

test("Go To back into a finished rep makes it current; later reps fold together", () => {
  const list = entries({ results: doneThrough(6), seg_idx: 3 });
  assert.deepEqual(shape(list), [
    "done:0",
    "block:4 × Interval + Recovery",
    "fold:Rep 1 done",
    "done:3",
    "done:4",
    "current:3",
    "upcoming:4",
    "fold:Reps 3–4",
    "upcoming:9",
  ]);
  assert.equal(list[1].progress, "rep 2 of 4");
  assert.equal(list[5].row.attemptLabel, "2nd");
  assert.equal(list[7].state, "mixed");
  assert.equal(list[7].detail, null);
});

test("a block the rider is not in folds whole", () => {
  const ahead = entries({ results: [], seg_idx: 0 });
  assert.deepEqual(shape(ahead), ["current:0", "block:4 × Interval + Recovery", "fold:Reps 1–4 · 4 to go", "upcoming:9"]);
  assert.equal(ahead[1].progress, "4 reps");
  assert.equal(ahead[2].detail, "14:00");

  const behind = entries({ results: doneThrough(8), seg_idx: 9 });
  assert.deepEqual(shape(behind), ["done:0", "block:4 × Interval + Recovery", "fold:Reps 1–4 done", "current:9"]);
  assert.equal(behind[1].progress, "done");
  assert.deepEqual(behind[1].reps, ["done", "done", "done", "done"]);
});

test("rows without repeat data stay flat", () => {
  const flat = REPEATS.map(({ repeat, ...rest }) => rest);
  const list = entries({ segments: flat, results: doneThrough(4), seg_idx: 5 });
  assert.ok(list.every((e) => e.kind === "row"));
  assert.equal(list.length, REPEATS.length);
});

test("a block holding a nested repeat stays flat while its inner blocks fold", () => {
  // 2 × [Tempo, 2 × [Sprint]]: the outer block's own rows are not contiguous.
  const outer = (rep) => ({ block_index: 0, rep_number: rep, rep_count: 2 });
  const inner = (block, rep) => ({ block_index: block, rep_number: rep, rep_count: 2 });
  const nested = [
    segment({ label: "Tempo", repeat: outer(1) }),
    segment({ label: "Sprint", duration_s: 20, start_pct: 150, end_pct: 150, repeat: inner(1, 1) }),
    segment({ label: "Sprint", duration_s: 20, start_pct: 150, end_pct: 150, repeat: inner(1, 2) }),
    segment({ label: "Tempo", repeat: outer(2) }),
    segment({ label: "Sprint", duration_s: 20, start_pct: 150, end_pct: 150, repeat: inner(2, 1) }),
    segment({ label: "Sprint", duration_s: 20, start_pct: 150, end_pct: 150, repeat: inner(2, 2) }),
  ];
  assert.deepEqual(shape(entries({ segments: nested, results: [], seg_idx: 0 })), [
    "current:0",
    "block:2 × Sprint",
    "fold:Reps 1–2 · 2 to go",
    "upcoming:3",
    "block:2 × Sprint",
    "fold:Reps 1–2 · 2 to go",
  ]);
});
