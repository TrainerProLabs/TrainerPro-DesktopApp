---
id: cadence-nag
platform: macos
application: TrainerPro QA.app
---

# Cadence nagger in the HUD and the Player

## Purpose

Exercise what only the running application can show: the pacer sounding while
the main window is hidden, the HUD window shaking without losing its place or
taking focus, and turning the nagger off mid-ride. When a nag is due belongs to
`crates/tp-core/tests/cadence_nag.rs`, and tick timing to
`frontend/cadenceNag.test.mjs`.

## Preconditions

- Use a newly built, packaged TrainerPro QA application, not `tauri dev`.
- Follow the [QA runner guide](../README.md) for identity and profile setup.
- **Simulated KICKR** is connected. It pedals at about 88 rpm. The
  [`connect-simulated-devices`](connect-simulated-devices.md) scenario can
  establish the connection.
- `testdata/workouts/cadence-nag.zwo` is imported as **Cadence nag check**: 45
  seconds each at 100, 75 and 88 rpm.
- Sound is on in the Player and the system output is audible. Reduce Motion is
  off in the system's accessibility settings.
- Another application, such as a text editor, is open to type in.

## Steps

1. Open **Settings**, **Cadence**. On a new profile expect the nagger to be off,
   limits of 7 rpm, a first nag after 3 s, repeats every 8 s, and 3 nags.
2. Select **Too slow**, then **Too fast**. Expect six evenly spaced ticks each
   time, the second set lower in pitch.
3. Turn on **Nag me when I miss a cadence target**, set the pacer volume to 80
   and select **Save**. Quit TrainerPro QA, open it again, and expect both
   choices to be kept.
4. Ride **Cadence nag check**: select **Start**, then **Mini**. Click into the
   other application and type steadily. About 8 seconds into the interval expect
   the HUD to shake for half a second and return exactly to its place, with six
   high ticks, and every keystroke to reach the other application.
5. Expect the same about 8 and 16 seconds later, and no fourth nag.
6. Skip to the 75 rpm interval. Just as the HUD next shakes, drag it. Expect the
   shake to stop and the HUD to stay where it was dropped, with five low ticks.
7. Press `m` for the Player and wait for the next nag. Expect the rpm reading,
   not the window, to shake. While the ticks play, select **Nag**. Expect them to
   stop at once, the button to read **Nag off**, and no nag for 15 seconds.
8. Right-click the 75 rpm interval on the graph to restart it, and turn **Nag**
   back on. At the first nag, pause the ride while it ticks and expect silence.
   Resume, and expect the next nag no sooner than 8 seconds later.
9. While that nag ticks, mute with the sound button and expect silence. Unmute.
10. Skip to the 88 rpm interval. Expect no nag, and the end chime as usual.
11. Turn on Reduce Motion in the system's accessibility settings and ride the
    first interval again. Expect ticks but no shake, in the HUD and the Player.
    Turn Reduce Motion back off.

## Success

- Every expectation above was observed.
- No pacer overlapped a countdown.
- No error toast is visible.

When every assertion holds, report:

```text
PASS cadence-nag: pacer, shake, focus, drag and mid-ride switch
```

Otherwise report `FAIL cadence-nag`, the failed step, and the observed state.
