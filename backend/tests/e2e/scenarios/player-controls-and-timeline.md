---
id: player-controls-and-timeline
platform: macos
application: TrainerPro QA.app
---

# Player controls and workout timeline

## Preconditions

- Follow the [QA runner guide](../README.md) and connect **Simulated KICKR**
  and **Simulated HRM**.
- Choose a workout with a warm-up followed by a repeat block, such as
  `samples/sweetspot_3x10.zwo`. Start at 100% intensity with ERG on.

## Steps

1. Select **Ride this workout** and expand the workout table if needed. The
   first interval is outlined and its measurement columns show dashes.
   With no button focused, press Space. The Player should still show **Start**.
2. Select **Start**. Wait for the clock to advance and the first row to show
   average watts, rpm and bpm. Click **+1%** and check for 101% intensity.
   Click **−1%** and check that the intensity badge disappears.
3. Select **Pause** and note the elapsed ride time. Click **Skip**. The
   first row should show **Skipped**, time ridden and its averages. The
   first rep should be current. Check that the ride clock stays still.
4. Collapse and reopen the table. Check that the skipped row and its
   averages remain. Select **Resume** and check that the clock advances.
5. Select **Mini** and check the rep count. Press Escape to return to the
   Player. The same rep and the skipped row should still be visible.
6. Turn **ERG** off and press `e` to restore it. Press `s` to advance to
   recovery. The interval just left should also be marked **Skipped**.
7. Select **End ride**, confirm if prompted and check that the activity
   summary opens. Select **Done**.

## Success

Report `PASS player-controls-and-timeline` if all checks pass. Otherwise
report `FAIL player-controls-and-timeline` with the first failed step and
the visible state.
