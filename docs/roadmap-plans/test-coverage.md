# Ride-path and frontend store coverage

**Purpose:** Close the largest coverage gaps: the backend ride path and the
frontend store.
**Audience:** Maintainers reviewing or implementing test-infrastructure work.
**Status:** Approved

## Outcome

CI reports coverage on every pull request and holds Rust line coverage at a
floor (`npm run coverage`, `tools/coverage/`). The riding path (trainer connected, workout
started, recorded, finalized as an Activity) gains backend tests driven by the
simulators. That path is the product's core and is the least-tested part of
the backend today. The frontend's untested state and screen logic gets a
practical home for tests.

## Baseline

Measured with `npm run coverage` on 2026-12-12: Rust **81.5% of lines**
(excluding the hardware-only BLE drivers; floor 81%), frontend **28.1%**
(tests load 22 of 56 modules). The largest Rust gaps are `player_runtime.rs`
(14%), `tp-ble/device_manager.rs` (19%), `device_hub.rs` (13%) and
`commands/player.rs` (33%); `commands/device.rs` and `commands/mini_hud.rs`
are untested. No frontend test loads `state.ts`, `App.tsx` or any screen
except `Player.voice.ts`.

## Documentation drift

`CONTRIBUTING.md` asks for automated coverage of "a complete simulated ride".
`tp-core/tests/full_ride.rs` covers the engine, but no test runs the backend
ride: player runtime, journal, finalization, FIT artifact and Activity row.
This plan treats `CONTRIBUTING.md` as the intent and the code as the gap.

## Acceptance criteria

- [ ] The player runtime, device hub and the commands they serve are generic
      over the Tauri `Runtime`. The scenario harness registers the production
      command list instead of its own copy.
- [ ] A backend scenario connects the simulated trainer and HRM, starts a
      workout, rides it to completion and finalizes it. It checks the Activity
      row, the FIT artifact decodes with `tp-core`'s reader, and Next Up marks
      the scheduled occurrence done.
- [ ] Further ride scenarios cover pause and resume, skipping a segment,
      intensity changes, a trainer disconnect mid-ride (taking the status
      receiver first), and discarding a ride.
- [ ] `player_runtime.rs`, `device_hub.rs` and `commands/player.rs` reach at
      least 70% line coverage, and the PR raises the Rust floor in
      `tools/coverage/rust.mjs` to the new total rounded down.
- [ ] Frontend tests cover `state.ts` store transitions for device status,
      player state and provider events, through mocked IPC.

## Out of scope

- Real BLE drivers and the adapter paths in `device_manager.rs`. They need
  hardware and stay a manual gate.
- Workout planner and library sources (`workout_planner_source.rs`,
  `whatsonzwift_source.rs`), consistent with the earlier CI plan.
- React component rendering tests for screens. See Decisions.

## Design

**Runtime-generic backend.** About 49 `AppHandle` uses in `backend/src`
default to the Wry runtime. Making `player_runtime::spawn`, the `DeviceHub`
forwarders and the device, player and mini HUD commands generic over
`R: Runtime` is mechanical: the code uses only `Manager` and `Emitter`, which
the mock runtime implements. The mini HUD window code is the one place that
may need real window APIs; if so it stays Wry-only behind the existing
command boundary. With every command generic, `lib.rs` exposes one function
that registers the handler, used by both `run()` and the test harness. That
closes the review finding left open in PR #69.

**Ride scenarios.** They use the existing `simulator` feature and
`tp-ble`'s simulated trainer and HRM, through `DeviceManager` as production
does. Time is the open question: the runtime ticks on a wall clock. Scenarios
use short workouts (a few seconds) rather than a clock abstraction, unless
the player already accepts a tick source. Checking that is the first step of
implementation.

**Frontend state.** `state.ts` is a Zustand store fed by IPC events. Tests
replace `@tauri-apps/api` through an esbuild alias in the test build and
drive events directly, in the style of the existing `*.test.mjs` files.

## Test strategy

New tests live in `backend/tests/` (ride scenarios) and `frontend/*.test.mjs`
(store). Device fault scenarios obtain the status receiver before injecting
the fault, per `AGENTS.md`. Coverage of the generic refactor is the existing
suite plus the scenarios passing unchanged.

Manual gates stay open: physical BLE connect, disconnect and reconnect,
packaged TrainerPro QA runs of the ride, FIT accepted by Garmin, and Windows.

## Risks

- **Wall-clock ride tests may be slow or flaky.** Keep each ride under a few
  seconds and run the repeat check (15 runs) before merging.
- **Device lifecycle.** The generic refactor touches the device hub's event
  forwarders. It must not change ordering or which stream is authoritative.
  A retained device object still proves ownership, not connectivity.

## Decisions

1. The player runtime, device hub and their commands become generic over the
   Tauri `Runtime`.
2. No DOM test library for now. Test the store, and extract screen logic into
   plain modules as screens change.
3. Two remaining PRs, after the coverage reporting PR: generic runtime plus
   ride scenarios, which raises the floor; and frontend store tests.
