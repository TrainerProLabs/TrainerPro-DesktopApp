# Player position caret

**Purpose:** Replace the Player graph's progress cursor with a caret above the chart and a full-height hairline (design board B6).
**Audience:** The maintainer approving the plan and whoever implements it with `build-code`.
**Status:** Approved

## Outcome

Today the rider finds their place in the workout through the darkened past and a
2 px white line that rises only to the top of the current interval. That line
competes with the white power trace and is easy to lose from the saddle. A caret
above the chart, which never sits on the data, plus a quiet full-height hairline,
makes the position readable at a glance while keeping the trace and zone blocks
clean.

The agreed look is board
[B6 · Top caret only](https://claude.ai/artifact/MozkWRmAG4v3yYfKKmkYnK#artboard-CaretsTop)
on the position-indicator canvas.

## Acceptance criteria

- [ ] While a workout is loaded in the Player, a downward caret 22 px wide and 13 px tall sits above the chart, its tip at the current elapsed time. Checked by the render test and in a `npm run tauri:qa` ride.
- [ ] A 1 px hairline at 55% opacity runs the full chart height at the same x, replacing the line that stopped at the interval's top. Checked by the render test (`y1` 0, `y2` = graph height, non-scaling stroke).
- [ ] The caret and hairline keep their pixel size when the window is resized, with no horizontal stretching. Checked manually by resizing the QA app.
- [ ] The darkened past, power and cadence traces, selection outline, tooltip and right-click "Go to" behave as before, and hover still reaches intervals under the caret's x. Checked by the render test and manually.
- [ ] Graphs without `progressS` (Library, Planner, Next up, Workout detail, Builder) render no caret, no band and no hairline. Checked by the render test.
- [ ] `docs/SPEC.md` describes the new marker in place of "The cursor reaches the active interval's top." Checked in the diff.
- [ ] `npm run test:frontend` and `npm run build` pass.

## Out of scope

- An elapsed-time label beside the caret (board B2) or an interval-progress track (board B4).
- Any change to the mini HUD, which has no workout graph.
- Changes to the darkened past, the trace colours or the zone palette.
- Thumbnail graphs outside the Player.
- Rust, IPC payloads and `frontend/ipc.ts`: the Player already passes `player.elapsed_s` as `progressS`.

## Design

**Ownership.** `frontend/components/WorkoutGraph.tsx` owns the cursor. Only
`frontend/screens/Player.tsx` passes `progressS`, so the change is gated on that
prop and every other caller is untouched. No new component or helper: the
caret is part of the graph's existing progress layer.

**Hairline.** The current `<line>` from `cursorTop(progressS)` to `height` becomes
a line from 0 to `height` with `stroke="#e6edf3"`, `strokeOpacity` 0.55,
`strokeWidth` 1 and `vectorEffect="non-scaling-stroke"`. The SVG uses
`preserveAspectRatio="none"`, so without the non-scaling stroke the width
stretches with the window, as the current 2 px line does. `cursorTop` has no
other use and is removed. The line stays in its layer: over the hit rects with
`pointerEvents="none"`, under the traces.

**Caret.** The caret is an HTML element, not SVG. Like the scale labels, it would
be distorted inside the stretched SVG. `WorkoutGraph` renders, only when
`progressS` is defined, a band above the plot holding one `aria-hidden`
`span.graph-now-caret`. The span is positioned at
`left: (progressS / durationS) × 100%` with `translateX(-50%)` and drawn as a CSS
triangle in `#e6edf3`. It is not clamped at the ends: its tip always marks the
exact position, so at 0:00 and at the finish half of it sits past the chart's
edge.

**Layout.** In the board the frame surrounds the plot only, with the caret above it.
`.player-graph` in `frontend/styles.css` currently carries the frame
(background, border, radius, `overflow: hidden`) and the 30vh height. The frame
moves to a `.graph-plot` element wrapping the SVG and its HTML labels. The band
sits above it, so `.player-graph` keeps its height and loses the frame and the
overflow clip that would cut off the caret at the ends.

Named constants, in the narrowest scope (CSS custom properties beside the rule,
or constants in `WorkoutGraph.tsx` if set inline):
`NOW_CARET_WIDTH_PX` = 22, `NOW_CARET_HEIGHT_PX` = 13,
`NOW_CARET_GAP_PX` = 3 (caret tip to plot), and `NOW_HAIRLINE_OPACITY` = 0.55.
The band's height is caret height plus gap.

**Documents.** Replace the cursor sentence in `docs/SPEC.md` (Player section) with
the caret-and-hairline behavior. `docs/architecture.md` and `docs/PRODUCT.md` do
not describe the cursor. No `docs/ROADMAP.md` item covers this, so nothing links
here.

## Test strategy

- New `frontend/workoutGraph.test.mjs`, in the style of `frontend/miniHud.test.mjs`:
  bundle `WorkoutGraph.tsx` with esbuild and render it with
  `react-dom/server` `renderToStaticMarkup`. It asserts that:
  - with `progressS` set, the caret element is present at the expected `left` percentage;
  - the hairline spans `y1` 0 to `y2` = `height` with a non-scaling stroke;
  - without `progressS`, there is no caret element, band or hairline;
  - the hit rects still precede the progress layer.
  If `renderToStaticMarkup` cannot load in that setup, say so in the PR rather than
  adding a test-only export.
- `npm run test:frontend`, then `npm run build`. No Rust changes, so `cargo test` is
  not affected. Run it only if the PR touches Rust.
- Manual, `npm run tauri:qa` with the simulator:
  - ride through a workout and use "Go to" on a later interval;
  - pause, and finish the workout;
  - resize the window from narrow to full screen;
  - check the caret at 0:00 and at the end;
  - check hover and the tooltip on the interval under the caret.
- Before calling it done, run `npm run tauri:qa:build -- --bundles app` and check
  the same ride.

## Risks

- **Vertical space.** The band takes 16 px from a chart that is `30vh` with a
  140 px minimum. On short windows the plot gets about 11% shorter.
- **Frame move.** Moving the frame off `.player-graph` touches the Player only.
  The tooltip and "Go to" menu position themselves inside `.graph-wrap`, so check
  that neither shifts by the band's height. Removing the overflow clip must not let
  the tooltip spill past the Player's edge.
- **Losing "on this block".** The current cursor's height says which block is being
  ridden. The full hairline gives that up and relies on the darkened past and the
  outlined active interval instead.

## Decisions

- **Hairline height:** full chart height, as drawn on B6. It replaces the line that
  rose only to the active interval's top; the outlined active interval keeps the
  "on this block" cue.
- **Band placement:** the caret sits in a band above the framed plot, as drawn.
