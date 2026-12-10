import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, test } from "node:test";

// WorkoutGraph and react-dom/server go into one bundle so they share React.
let render;
before(async () => {
  const result = await build({
    stdin: {
      contents: `
        import { createElement } from "react";
        import { renderToStaticMarkup } from "react-dom/server.browser";
        import WorkoutGraph from "./components/WorkoutGraph.tsx";
        export const render = (props) => renderToStaticMarkup(createElement(WorkoutGraph, props));
      `,
      resolveDir: new URL(".", import.meta.url).pathname,
      loader: "js",
    },
    bundle: true, format: "esm", platform: "node", jsx: "automatic", write: false,
    define: { "process.env.NODE_ENV": '"production"' },
  });
  ({ render } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
});

const DURATION_S = 3600;
const HEIGHT = 140;
const GRAPH = [[0, 50], [600, 50], [600, 90], [1800, 90], [1800, 60], [3600, 60]];
const segment = (duration_s, pct) => ({
  kind: "steady", label: "", note: null, duration_s, start_pct: pct, end_pct: pct, cadence_rpm: null,
});
const SEGMENTS = [segment(600, 50), segment(1200, 90), segment(1800, 60)];

function player(progressS) {
  return render({
    graph: GRAPH, durationS: DURATION_S, progressS, height: HEIGHT,
    segments: SEGMENTS, ftp: 250, activeIndex: 1, onGoTo: () => {},
  });
}

const caretLeftPct = (html) => {
  const m = html.match(/class="graph-now-caret" style="left:([\d.]+)%"/);
  return m ? Number(m[1]) : null;
};
const hairline = (html) => html.match(/<line class="graph-now-hairline"[^>]*>/)?.[0] ?? null;

test("the caret's tip sits at the elapsed share of the workout", () => {
  assert.ok(Math.abs(caretLeftPct(player(1250)) - (1250 / DURATION_S) * 100) < 1e-9);
  assert.equal(caretLeftPct(player(0)), 0);
  assert.equal(caretLeftPct(player(DURATION_S)), 100);
});

test("the caret rides in a band above the framed plot", () => {
  const html = player(1250);
  const band = html.indexOf('class="graph-now-band"');
  const plot = html.indexOf('class="graph-plot"');
  assert.ok(band >= 0 && plot > band, "band precedes the plot");
  assert.ok(html.indexOf("<svg") > plot, "the SVG is inside the plot, not the band");
  assert.match(html, /class="graph-now-band" aria-hidden="true"/);
});

test("the hairline spans the full plot height at a fixed pixel width", () => {
  const line = hairline(player(1250));
  assert.ok(line, "hairline drawn");
  assert.match(line, /y1="0"/);
  assert.match(line, new RegExp(`y2="${HEIGHT}"`));
  assert.match(line, /vector-effect="non-scaling-stroke"/);
  assert.match(line, /pointer-events="none"/);
});

test("the position marker is layered over the hover targets without blocking them", () => {
  const html = player(1250);
  const lastHitRect = html.lastIndexOf('fill="transparent"');
  assert.ok(lastHitRect >= 0 && html.indexOf('class="graph-now-hairline"') > lastHitRect);
});

test("graphs without a ride position draw no caret, band or hairline", () => {
  const detail = render({ graph: GRAPH, durationS: DURATION_S, height: HEIGHT, segments: SEGMENTS, ftp: 250 });
  const thumbnail = render({ graph: GRAPH, durationS: DURATION_S, height: 80 });
  for (const html of [detail, thumbnail]) {
    assert.doesNotMatch(html, /graph-now-caret|graph-now-band|graph-now-hairline|graph-progress|graph-plot/);
  }
});
