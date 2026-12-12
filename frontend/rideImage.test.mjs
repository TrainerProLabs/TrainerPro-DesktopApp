import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, test } from "node:test";

let rideImageModel, rideImageTitle, GRAPH_WIDTH_PX, GRAPH_HEIGHT_PX;
before(async () => {
  const result = await build({
    entryPoints: [new URL("./rideImage.ts", import.meta.url).pathname],
    bundle: true, format: "esm", platform: "node", write: false,
  });
  ({ rideImageModel, rideImageTitle, GRAPH_WIDTH_PX, GRAPH_HEIGHT_PX } =
    await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
});

const FTP_W = 300;
const BLUE = "#388bfd";
const GREY = "#6e7681";
const AMBER = "#d29922";

const summary = (overrides = {}) => ({
  workout_name: "Threshold",
  started_at_unix_ms: new Date(2026, 11, 11, 7, 45).getTime(),
  timer_s: 2400,
  normalized_power_w: 240,
  intensity_factor: 0.8,
  training_stress_score: 104.6,
  average_heart_rate_bpm: 120,
  max_heart_rate_bpm: 152,
  work_kj: 1292,
  ...overrides,
});

/** Segments of `[seconds, target, end target]`, sampled at 1 Hz. */
function recording(segments, { heartRate = () => 120, power = (target) => target } = {}) {
  let start = 0;
  const result = { ftp_w: FTP_W, average_cadence_rpm: 86, segments: [], samples: [] };
  for (const [seconds, from, to = from] of segments) {
    result.segments.push({ timer_start_s: start, timer_duration_s: seconds });
    for (let i = 0; i < seconds; i++) {
      const target = from === null ? null : from + ((to - from) * i) / seconds;
      const t = start + i;
      result.samples.push({ timer_s: t, power_w: power(target, t), target_power_w: target, heart_rate_bpm: heartRate(t) });
    }
    start += seconds;
  }
  return result;
}

const height = ([, y]) => GRAPH_HEIGHT_PX - y;

test("a day or date in front of the workout name is dropped", () => {
  for (const [name, title] of [
    ["Fri - Z4 2x20 min @ 279 / 284 W", "Z4 2x20 min @ 279 / 284 W"],
    ["2026-12-10 Thu - Easy spin 60 min", "Easy spin 60 min"],
    ["2026-12-10: Easy spin", "Easy spin"],
    ["Saturday – Long ride", "Long ride"],
    ["Monday Madness", "Monday Madness"],
    ["Sunset - 3x12", "Sunset - 3x12"],
    ["Sweet Spot 3x10", "Sweet Spot 3x10"],
    ["Fri - ", "Fri - "],
  ]) {
    assert.equal(rideImageTitle(name), title);
  }
});

const levels = (block) => new Set(block.top.map(([, y]) => y.toFixed(6)));

test("blocks are the workout: target heights, zone colours and planned widths", () => {
  const { blocks } = rideImageModel(summary(), recording([[600, 140], [1200, 280], [600, 170]]));
  assert.deepEqual(blocks.map((b) => b.color), [GREY, AMBER, BLUE]);
  assert.deepEqual(blocks.map((b) => [b.x0, b.x1]), [[0, 270], [270, 810], [810, GRAPH_WIDTH_PX]]);
  for (const block of blocks) assert.equal(levels(block).size, 1, "a steady target is flat");
  assert.ok(Math.abs(height(blocks[1].top[0]) - 2 * height(blocks[0].top[0])) < 1e-6, "twice the target");
});

test("a ramp slopes between its targets", () => {
  const [block] = rideImageModel(summary(), recording([[600, 150, 225]])).blocks;
  const heights = block.top.map(height);
  assert.ok(heights.every((h, i) => i === 0 || h >= heights[i - 1]));
  assert.ok(Math.abs(heights.at(-1) / heights[0] - 1.5) < 0.01);
});

test("measured power never changes the blocks, and the power line shows it", () => {
  const spinUp = (target, t) => Math.min(target, 20 + 20 * t);
  const asPlanned = rideImageModel(summary(), recording([[60, 130]]));
  const measured = rideImageModel(summary(), recording([[60, 130]], { power: spinUp }));
  assert.deepEqual(measured.blocks, asPlanned.blocks);

  const [line] = measured.powerLines;
  assert.equal(line.length, 60, "every reading of a short ride is drawn");
  const pxPerW = height(asPlanned.blocks[0].top[0]) / 130;
  line.forEach((point, t) => assert.ok(Math.abs(height(point) - pxPerW * spinUp(130, t)) < 1e-6, `second ${t}`));
});

test("an easy ride looks easy", () => {
  const { blocks, ftpY } = rideImageModel(summary(), recording([[60, 130]]));
  assert.ok(height(blocks[0].top[0]) < GRAPH_HEIGHT_PX / 2);
  assert.ok(ftpY > 0 && ftpY < blocks[0].top[0][1]);
});

test("power above the scale is pinned to the top of the graph", () => {
  const { powerLines } = rideImageModel(summary(), recording([[60, 130]], { power: () => 900 }));
  assert.ok(powerLines[0].every(([, y]) => y === 0));
});

test("a segment without targets is open, and one skipped unridden is absent", () => {
  const free = recording([[600, 150], [600, null]], { power: () => 180 });
  free.segments.splice(1, 0, { timer_start_s: 599.5, timer_duration_s: 0.5 });
  free.segments[0].timer_duration_s = 599.5;
  const { blocks, powerLines } = rideImageModel(summary(), free);
  assert.deepEqual(blocks.map((b) => b.open), [false, true]);
  assert.equal(powerLines.length, 1);
});

test("a long ride's lines average the readings that share a place", () => {
  const jitter = (target, t) => target + (t % 2 ? 10 : -10);
  const { powerLines, blocks } = rideImageModel(summary(), recording([[7200, 200]], { power: jitter }));
  assert.ok(powerLines[0].length <= GRAPH_WIDTH_PX / 2 + 1);
  for (const point of powerLines[0]) assert.ok(Math.abs(height(point) / height(blocks[0].top[0]) - 1) < 0.01);
});

test("a dropout is crossed when momentary and breaks the line otherwise", () => {
  const ride = (from, to) => {
    const missing = (t) => t >= from && t < to;
    return rideImageModel(summary(), recording([[3600, 200]], {
      heartRate: (t) => (missing(t) ? null : 130), power: (target, t) => (missing(t) ? null : target),
    }));
  };
  for (const [from, to, lines] of [[0, 0, 1], [1000, 1004, 1], [1000, 1060, 2]]) {
    assert.equal(ride(from, to).heartRateLines.length, lines);
    assert.equal(ride(from, to).powerLines.length, lines);
  }
});

test("heart rate stays inside the graph at any level", () => {
  for (const bpm of [45, 120, 205]) {
    const { heartRateLines } = rideImageModel(summary(), recording([[600, 200]], { heartRate: () => bpm }));
    for (const point of heartRateLines.flat()) assert.ok(height(point) >= 0 && point[1] >= 0, `${bpm} bpm`);
  }
});

test("the card reads the ride's date and totals", () => {
  const model = rideImageModel(summary(), recording([[2400, 240]]));
  assert.equal(model.date, "Friday, December 11");
  assert.equal(model.heartRateKey, "Heart rate, max 152 bpm");
  const read = (stats) => stats.map(({ label, value, unit }) => [label, value, unit]);
  assert.deepEqual(read(model.headline), [["Time", "40:00", null], ["Normalized power", "240", "W"], ["TSS", "105", null]]);
  assert.deepEqual(read(model.details), [
    ["Intensity", "0.80", null], ["Work", "1,292", "kJ"], ["Heart rate", "120", "bpm"], ["Cadence", "86", "rpm"],
  ]);
});

test("what was not measured is left out", () => {
  const noHeartRate = rideImageModel(
    summary({ average_heart_rate_bpm: null, max_heart_rate_bpm: null }),
    recording([[600, 200]], { heartRate: () => null }),
  );
  assert.deepEqual(noHeartRate.heartRateLines, []);
  assert.equal(noHeartRate.heartRateKey, null);
  assert.ok(!noHeartRate.details.some(({ label }) => label === "Heart rate"));

  const nothing = rideImageModel(
    summary({
      normalized_power_w: null, intensity_factor: null, training_stress_score: null,
      average_heart_rate_bpm: null, max_heart_rate_bpm: null, work_kj: 0, timer_s: 0,
    }),
    { ftp_w: FTP_W, average_cadence_rpm: null, segments: [], samples: [] },
  );
  assert.deepEqual(nothing.blocks, []);
  assert.deepEqual(nothing.powerLines, []);
  assert.deepEqual(nothing.headline.map(({ label }) => label), ["Time"]);
  assert.deepEqual(nothing.details, []);
});
