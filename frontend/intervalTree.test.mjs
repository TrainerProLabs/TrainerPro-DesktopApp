import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, test } from "node:test";

let buildIntervalTree;
before(async () => {
  const result = await build({
    entryPoints: [new URL("./intervalTree.ts", import.meta.url).pathname],
    bundle: true, format: "esm", platform: "node", write: false,
  });
  ({ buildIntervalTree } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
});

function step(duration_s, pct, repeat = null, cadence_rpm = null) {
  return {
    kind: "steady", label: "Steady", note: null, duration_s,
    start_pct: pct, end_pct: pct, cadence_rpm, repeat,
  };
}

/** Rows for `reps` repetitions of `steps`, tagged with one block index. */
function block(block_index, reps, steps) {
  const rows = [];
  for (let rep = 1; rep <= reps; rep++) {
    for (const [duration_s, pct] of steps) {
      rows.push(step(duration_s, pct, { block_index, rep_number: rep, rep_count: reps }));
    }
  }
  return rows;
}

function shape(nodes) {
  return nodes.map((n) =>
    n.type === "single"
      ? n.seg.duration_s
      : { reps: n.reps, steps: n.children.map((c) => c.duration_s) });
}

test("three- and four-step repeat blocks group by their block", () => {
  const rows = [
    step(600, 55),
    ...block(0, 4, [[180, 68], [60, 62], [360, 65]]),
    ...block(1, 4, [[30, 45], [15, 45], [30, 45], [15, 45]]),
    step(300, 50),
  ];
  assert.deepEqual(shape(buildIntervalTree(rows)), [
    600,
    { reps: 4, steps: [180, 60, 360] },
    { reps: 4, steps: [30, 15, 30, 15] },
    300,
  ]);
});

test("adjacent blocks with identical steps stay separate", () => {
  const rows = [...block(0, 2, [[60, 100]]), ...block(1, 3, [[60, 100]])];
  assert.deepEqual(shape(buildIntervalTree(rows)), [
    { reps: 2, steps: [60] },
    { reps: 3, steps: [60] },
  ]);
});

test("outer steps of a nested repeat stay single instead of a wrong count", () => {
  // Outer block 0 (×2): 120 s, then inner block 1 or 2 (×3 of 30 s).
  const outer = (rep) => step(120, 80, { block_index: 0, rep_number: rep, rep_count: 2 });
  const rows = [outer(1), ...block(1, 3, [[30, 110]]), outer(2), ...block(2, 3, [[30, 110]])];
  assert.deepEqual(shape(buildIntervalTree(rows)), [
    120, { reps: 3, steps: [30] }, 120, { reps: 3, steps: [30] },
  ]);
});

test("rows without repeat positions still infer on/off pairs", () => {
  const rows = [step(60, 120), step(60, 50), step(60, 120), step(60, 50), step(300, 50)];
  assert.deepEqual(shape(buildIntervalTree(rows)), [{ reps: 2, steps: [60, 60] }, 300]);
});

test("tracked rows outside any repeat are not merged by inference", () => {
  const rows = [step(60, 70), step(60, 70), ...block(0, 2, [[30, 100]])];
  assert.deepEqual(shape(buildIntervalTree(rows)), [60, 60, { reps: 2, steps: [30] }]);
});
