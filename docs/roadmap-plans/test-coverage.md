# Frontend store coverage

**Purpose:** Close the largest frontend coverage gap, the `state.ts` store.
**Audience:** Maintainers reviewing or implementing test-infrastructure work.
**Status:** Approved

## Outcome

CI reports coverage on every pull request (`npm run coverage`,
`tools/coverage/`), and the backend ride path has simulator scenarios. The
frontend's application state still has no tests: `state.ts` turns IPC events
into what every screen shows, and a regression there is invisible to CI.

## Baseline

Frontend line coverage is **28.1%** (tests load 22 of 56 modules, measured
2026-12-12). No test loads `state.ts`, `App.tsx` or any screen except
`Player.voice.ts`.

## Acceptance criteria

- [ ] Frontend tests cover `state.ts` store transitions for device status,
      player state and provider events, through mocked IPC.

## Out of scope

- React component rendering tests for screens. See Decisions.

## Design

`state.ts` is a Zustand store fed by IPC events. Tests replace
`@tauri-apps/api` through an esbuild alias in the test build and drive events
directly, in the style of the existing `*.test.mjs` files.

## Test strategy

New tests live in `frontend/*.test.mjs` and run under `npm run test:frontend`
and the coverage report.

## Delivered so far

Coverage reporting with a Rust floor, and the simulator ride and device
scenarios on a runtime-generic backend. TrainerPro has no command that
discards a ride (`end_ride` always records), so "discarding a ride" is covered
as loading over a ride that never started and deleting the recorded Activity.

## Decisions

1. No DOM test library for now. Test the store, and extract screen logic into
   plain modules as screens change.
