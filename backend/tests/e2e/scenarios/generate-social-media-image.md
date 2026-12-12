---
id: generate-social-media-image
platform: macos
application: TrainerPro QA.app
---

# Generate a social media image of a ride

## Purpose

Exercise the path from the summary to a file on disk through the native save
dialog. What the image contains belongs to `frontend/rideImage.test.mjs` and
`backend/tests/scenario_ride_image.rs`.

## Preconditions

- Use a newly built, packaged TrainerPro QA application, not `tauri dev`, so
  the bundled font is the one under test.
- Follow the [QA runner guide](../README.md) for identity and profile setup.
- **Simulated KICKR** and **Simulated HRM** are connected. The
  [`connect-simulated-devices`](connect-simulated-devices.md) scenario can
  establish the connections.
- `samples/sweetspot_3x10.zwo` is imported into the QA library as
  **Sweet Spot 3x10**.

## Steps

1. Ride **Sweet Spot 3x10** for at least 30 seconds, skip to the first work
   interval, ride it for at least 30 seconds, then end the ride.
2. On the summary, select **Generate social media image…** and cancel the dialog.
   Expect no toast, and the button to be available again.
3. Select **Generate social media image…** again. Expect a suggested name starting
   with `TrainerPro_Sweet_Spot_3x10_` and ending in `.png`. Save it to a temporary
   folder. Expect the toast **Image saved**.
4. Open the saved file. Expect the TrainerPro logo, today's date,
   **Sweet Spot 3x10**, and totals that match the summary. The graph has two
   flat-topped blocks shaped and colored as in the builder, with a white power line
   and a red heart-rate line over them. The large figures are in a condensed
   typeface, not the system font.

## Success

- Every expectation above was observed.
- No error toast is visible.

When every assertion holds, report:

```text
PASS generate-social-media-image: image saved from the summary and matches the ride
```

Otherwise report `FAIL generate-social-media-image`, the failed step, and the observed
state.
