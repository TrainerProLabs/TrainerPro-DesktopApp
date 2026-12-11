---
id: mini-hud-finish-and-cues
platform: macos
application: TrainerPro QA.app
---

# Finish, cues and targets in the mini HUD

## Purpose

Exercise what only the running application can show: the HUD window growing
for a caption, the target strip, the end chime, and the hand-over from the
HUD to the summary. The view rules themselves belong to
`frontend/miniHud.test.mjs`.

## Preconditions

- Use a newly built, packaged TrainerPro QA application, not `tauri dev`.
- Follow the [QA runner guide](../README.md) for identity and profile setup.
- **Simulated KICKR** is connected. The
  [`connect-simulated-devices`](connect-simulated-devices.md) scenario can
  establish the connection.
- `samples/sweetspot_3x10.zwo` is imported into the QA library as
  **Sweet Spot 3x10**. A copy imported before repeat blocks were kept has no
  rep count; delete it and import the file again.
- Sound is on in the Player and the system output is audible.

## Steps

1. Open **Sweet Spot 3x10** and select **Ride this workout**. The stats row
   under the clocks shows five figures on one line and there is no **Stats**
   button in the controls.
2. Click the stats row, then press `d`. Expect the large strip to open in
   place and then collapse back to the single line.
3. Select **Start**, then **Mini**. Expect the main window to hide and the HUD
   to show watts, rpm, bpm and the interval clock over a target line reading
   **TARGET** and the warm-up's watts, with no blank band between the cell
   labels and the target line. The window is 100 px tall and the values are
   30 px. Hovering shows the control bar as a pill below the target line and
   grows the window to fit it; the cells, labels and target line stay
   uncovered. Moving the pointer down onto the pill keeps it; leaving the
   window takes it away and returns the window to 100 px.
4. Wait until 30 seconds into the warm-up. Expect a caption below the HUD
   reading **Welcome! Ease into it.**, the four cells, their labels and the
   target line still visible, and the caption to disappear with the window
   back to 100 px. Clicking the watts or rpm cell does nothing.
5. Hover the HUD and select skip. Expect the target line to read the
   interval's watts and **90 rpm**, with **REP 1 / 3** on its right, without
   either cell replacing its reading.
6. Raise the intensity by 1 % from the bar. Expect the target line's watts to
   rise to match the trainer's new target.
7. Turn ERG off from the bar. Expect the target line to stay and turn amber;
   turn ERG back on.
8. Watch the last five seconds of the interval. Expect the clock to turn
   amber and **next** with the following interval's watts to replace the rep
   count on the right of the target line, and the rep count to return once
   the new interval starts.
9. Select skip until the cool-down is the current interval, then skip once
   more to complete the workout. Expect the end chime once, the HUD green with
   ride totals and **Workout complete · summary in N s** counting down, and
   after about 4 seconds the HUD gone and the main window focused on the
   summary.
10. Ride the workout again without **Mini**: start, skip through every
    interval. Expect the end chime once and the summary.

## Success

- Every expectation above was observed.
- The HUD never showed live cells again after the workout completed.
- No error toast is visible.

When every assertion holds, report:

```text
PASS mini-hud-finish-and-cues: cues, targets, chime and summary hand-over
```

Otherwise report `FAIL mini-hud-finish-and-cues`, the failed step, and the
observed state.
