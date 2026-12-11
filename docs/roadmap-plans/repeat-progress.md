# Repeat progress in the mini HUD and lap table

**Purpose:** Show the rider which repetition of a repeat block they are riding, in the mini HUD and the Player's lap table.
**Audience:** Maintainers reviewing or implementing the change.
**Status:** Approved

## Outcome

A block such as 9 × [Interval 1:30, Recovery 2:00] reads as one block instead of
18 near-identical steps. The HUD's target strip says `REP 3 / 9`, and the lap
table expands only the rep being ridden. ZWO `IntervalsT` workouts, including
What's on Zwift, keep their repeat so they get the same display.

## Acceptance criteria

- [ ] Compiling a WorkoutSpec yields repeat blocks that place each segment
  inside its repeat, nested repeats included. Checked in
  `crates/tp-core/tests/workout_spec.rs`.
- [ ] Importing a ZWO `IntervalsT` stores a WorkoutSpec `repeat` of two steps,
  and exporting it writes `IntervalsT` again. An `IntervalsT` whose text events
  differ between reps stays flat, as today. Checked in
  `crates/tp-core/tests/parse_file.rs` and `workout_spec.rs`.
- [ ] `WorkoutSegmentRow.repeat` gives the rep number and rep count for segments
  inside a repeat and `null` otherwise. Cached What's on Zwift and WorkoutPlanner
  rows saved without the field still load. Checked in the
  `backend/src/commands/workout.rs` tests.
- [ ] During a ride, the HUD's target strip shows `REP n / m` on the right for
  a segment inside a repeat, and nothing there otherwise. Checked in
  `frontend/miniHud.test.mjs`.
- [ ] In a step's last `HUD_ENDING_LEAD_S` (5 s), the next-step preview replaces
  the rep count in the same place, so only one of them is ever shown. Checked in
  `frontend/miniHud.test.mjs`.
- [ ] The lap table shows the block holding the current segment as a header with
  its name, `rep n of m` and one bar per rep. Only the current rep's rows are
  expanded. Finished reps fold into one row, and reps still to come into another.
  Checked in `frontend/lapTable.test.mjs`.
- [ ] Clicking a folded row expands it. Skipped attempts, re-ride ordinals and
  the current row staying in view keep working, as does a Go To into a folded
  rep, which makes that rep current. Checked in `frontend/lapTable.test.mjs`.
- [ ] `docs/SPEC.md` describes the new HUD strip, the lap table folding and the
  ZWO import change, and the new
  `backend/tests/e2e/scenarios/repeat-progress.md` scenario passes in packaged
  TrainerPro QA.

## Out of scope

- The Player's main screen. Its interval clock and stats show no rep count.
- Running workouts.
- Converting ERG and MRC files, or ZWO files with repeated `SteadyState` steps,
  into repeats. Repeats are taken only from explicit structure.
- Previously imported local ZWO files. They stay flat until re-imported, while
  What's on Zwift entries refresh on their next launch (see
  [SPEC](../SPEC.md)).
- The Workout Detail screen, the workout graph and Build. They ignore the new
  field.
- FIT output. Laps stay one per segment.

## Design

**Ownership.** `tp-core` owns the repeat structure, as it already owns
compilation and parsing; the change stays pure. `ExecutableWorkout`
(`crates/tp-core/src/model.rs`) gains
`repeat_blocks: Vec<RepeatBlock>`, where
`RepeatBlock { first_segment_index, segments_per_rep, rep_count }` covers
`segments_per_rep × rep_count` consecutive segments. A block list, not a
per-segment vector, keeps one invariant (blocks lie within `segments` and nest
without overlapping) that `ExecutableWorkout` can check. It also lets
`from_executable` rebuild repeats. A method `segment_repeat(index)` returns the
innermost block's `SegmentRepeat { block_index, rep_number, rep_count }`.
`rep_number` counts from 1.

**Producers.**
- `compile_steps` (`crates/tp-core/src/workout_spec/compile.rs`) records one block
  each time it expands `CyclingStep::Repeat`, with nested instances recorded per
  outer repetition.
- `parse/zwo.rs` records a block for each `IntervalsT`.
- `WorkoutSpec::from_executable` rebuilds `CyclingStep::Repeat` from a block
  when every rep has identical segments and cues. Today the comment on
  `from_executable` says it "cannot recover … repeats"; this plan changes that
  for blocks the parser reports.

**IPC.** `WorkoutSegmentRow` (`backend/src/commands/workout.rs`) gains
`repeat: Option<SegmentRepeat>`, marked `#[serde(default)]` because `WozWorkout`
and `PlannerPreview` caches deserialize stored rows. `segment_rows` is the only
producer. Its Rust consumers are `whatsonzwift_source.rs`,
`workout_planner_source.rs` and `commands/player.rs`
(`PlayerWorkoutProfile`). In TypeScript, `frontend/ipc.ts` adds
`repeat: { block_index: number; rep_number: number; rep_count: number } | null`,
which `frontend/miniHud.ts`, `frontend/lapTable.ts` and
`frontend/components/RideLapTable.tsx` read.

**Mini HUD.** `HudInput` gains the current segment's `repeat`, and `HudStrip`
gains `rep: { number: number; count: number } | null`. `MiniHud.tsx` renders the
right slot as `next` when it is set (ending), otherwise as `rep`. That is option
N5 on the design canvas: the right side holds one item, so long targets don't
overflow it.

**Lap table.** `lapTableRows` returns a union of row kinds: the existing
`LapRow`, a `block-header`, and a `fold` row
(`{ reps: [first, last], state: "done" | "upcoming", expanded }`). The block
name joins one rep's step labels ("Interval + Recovery"). The finished fold
shows the duration-weighted average watts of the block's hardest step across
the folded reps. The upcoming fold shows the reps' total planned time. Which
folds are expanded is component state in `RideLapTable`, kept only for the
ride. Blocks other than the current one show their header and a single fold.
Done attempts fold by `segment_index`, so skips and re-rides land in the rep
they belong to.

## Test strategy

- `tp-core`: public tests in `tests/workout_spec.rs` cover blocks from compile,
  nesting, rebuilding in `from_executable`, and round trips through `to_zwo`.
  `tests/parse_file.rs` covers `IntervalsT` blocks and the flat fallback when
  text events differ between reps.
- Backend: the `commands/workout.rs` test module covers `segment_rows` repeat
  fields and deserializing a cached row without `repeat`.
- Frontend: `miniHud.test.mjs` covers the rep slot, the switch to next in the
  last 5 s, segments outside repeats, and the done state.
  `lapTable.test.mjs` covers headers, folds, averages, skips, re-rides, Go To
  into a folded rep, and nested blocks.
- Finish with `cargo test --workspace`, `npm run test:frontend` and
  `npm run build`.
- Manual: add `backend/tests/e2e/scenarios/repeat-progress.md`. It rides
  re-imported `samples/sweetspot_3x10.zwo` (`IntervalsT Repeat="3"`) in packaged
  TrainerPro QA and checks the HUD rep slot, the 5 s switch and the lap table
  folds. `mini-hud-finish-and-cues.md` uses the same sample, so its target-strip
  step needs the rep count added. Windows remains untested.

## Risks

- **Definition changes.** What's on Zwift entries refresh their content when
  launched, so their stored WorkoutSpec gains repeats under the same ID.
  Activities keep their own snapshots, and schedules keep their reference.
- **Provider export.** Workouts imported from ZWO now carry repeats into
  Garmin workout payloads. That path already handles Build's repeats, but
  ZWO-sourced shapes, such as cadence on recovery steps, need a test.
- **Build edit eligibility.** A repeat of two steady steps becomes editable in
  Build where it was not before.

## Decisions

- **Nested repeats.** The HUD and lap table show only the innermost repeat;
  outer levels get no count. Nested blocks are rare, and two counts need their
  own design.
- **`IntervalsT` with text events.** A block whose cues differ between reps
  stays flat, as today. WorkoutSpec repeats apply cues to every rep.
- **Finished-fold summary.** It shows the duration-weighted average watts of the
  block's hardest step across the folded reps.
- **Delivery.** One PR, including the ZWO import change, which the
  `samples/sweetspot_3x10.zwo` manual check depends on.
