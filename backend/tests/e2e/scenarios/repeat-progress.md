---
id: repeat-progress
platform: macos
application: TrainerPro QA.app
---

# Repeat progress in the mini HUD and lap table

## Purpose

Check that a ZWO `IntervalsT` block keeps its repeat on import and that the
running application shows where the rider is in it: the HUD's rep count and
the lap table's folded reps. The view rules themselves belong to
`frontend/miniHud.test.mjs` and `frontend/lapTable.test.mjs`.

## Preconditions

- Use a newly built, packaged TrainerPro QA application, not `tauri dev`.
- Follow the [QA runner guide](../README.md) for identity and profile setup.
- **Simulated KICKR** is connected. The
  [`connect-simulated-devices`](connect-simulated-devices.md) scenario can
  establish the connection.
- No **Sweet Spot 3x10** is in the QA library.

## Steps

1. Import `samples/sweetspot_3x10.zwo` from **Library**. Expect
   **Sweet Spot 3x10** in the list with no import warning.
2. Open it and select **Ride this workout**. Expect the lap table to show the
   warm-up row, then a **3 × Interval + Recovery** block title reading
   **3 reps** with three grey bars and a single **Reps 1–3 · 3 to go** row
   showing **45:00**, then the cool-down row.
3. Select **Start**, then skip once. Expect the block title to read
   **rep 1 of 3** with the first bar white, the interval row outlined, the
   recovery row under it, and **Reps 2–3 · 2 to go** under that.
4. Select **Mini**. Expect the HUD's target line to read the interval's watts
   and **90 rpm** on the left and **REP 1 / 3** on the right.
5. Watch the last five seconds of the interval. Expect **next** with the
   recovery's watts to replace **REP 1 / 3**, and **REP 1 / 3** to return when
   the recovery starts.
6. Hover the HUD and skip twice, so the second interval is current. Expect
   **REP 2 / 3**. Return to the Player with the bar's back button.
7. Expect the block title to read **rep 2 of 3** with one green bar, a
   **Rep 1 done** row above the outlined interval, and **Rep 3 to go** below
   its recovery. Click **Rep 1 done**. Expect rep 1's interval and recovery
   rows to appear under it with their averages; click it again to fold them.
8. Skip until the cool-down is current. Expect the block title to read
   **done** with three green bars and a single **Reps 1–3 done** row.

## Success

- Every expectation above was observed.
- The current row stayed in view throughout.
- No error toast is visible.

When every assertion holds, report:

```text
PASS repeat-progress: rep count in the HUD and folded reps in the lap table
```

Otherwise report `FAIL repeat-progress`, the failed step, and the observed
state.
