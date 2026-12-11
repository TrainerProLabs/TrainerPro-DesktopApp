# TrainerPro roadmap

**Purpose:** Record unfinished product outcomes, their order, and external
gates. **Audience:** Maintainers choosing the next line of work.

[PRODUCT.md](PRODUCT.md) owns direction and open product questions;
[SPEC.md](SPEC.md) owns current behavior. This roadmap has no date commitments.
Manual checks below remain open until supported by live evidence.

## Now — desktop reliability and release readiness

- Validate Zwift Ride controls on physical hardware, including pairing, button
  mappings, interrupted holds, recovery, and firmware compatibility.
- Verify the estimated speed/distance Settings option in packaged TrainerPro QA.
- Run the [mini HUD finish and cues](../backend/tests/e2e/scenarios/mini-hud-finish-and-cues.md)
  scenario in packaged TrainerPro QA; the HUD caption resize, the
  target strip and the end chime from a hidden main window are unverified,
  and Windows is untested.
- Run the [repeat progress](../backend/tests/e2e/scenarios/repeat-progress.md)
  scenario in packaged TrainerPro QA; the HUD's rep count and the lap table's
  folded reps are unverified in the running app, and Windows is untested.
- Validate estimated indoor speed/distance with a disposable Garmin upload,
  including speed graphs, lap totals, and pause timing.
- Complete Windows BLE and packaged-app validation, including Garmin browser sign-in.
- Complete live Garmin calendar edit/removal and account-switch cache checks;
  bounded cycling import, offline restart, and simulated execution are verified.
- Establish macOS signing/notarization and Windows signing before broad releases.

## Voice follow-ups

These are follow-ups, not additional release gates.

- Extend voice commands beyond the Player, with actions appropriate to each
  screen and availability checked against its current state.
- Improve recognition and command reliability under fan noise, varied phrasing,
  and microphone changes, reducing missed commands and unintended actions.
- Complete the [spoken-command](../backend/tests/e2e/scenarios/voice-player-simulated-workout.md)
  and [runtime-discontinuity](../backend/tests/e2e/scenarios/voice-runtime-discontinuities.md)
  scenarios, including speaker echo, focus, sleep/wake, input replacement,
  permission revocation, and continued pointer/keyboard operation.
- Measure long-session resource use, Player responsiveness, trainer control,
  and end-of-speech-to-action latency on the intended hardware floor.
- Validate voice on Windows; macOS results do not establish Windows support.
- Pursue the [Moonshine upstream follow-ups](../vendor/moonshine-wasm/README.md#upstream-follow-ups).
- Build an evaluation corpus only if field accuracy warrants it. The dataset
  and model repositories `simoeswolf/TrainerPro` on Hugging Face are reserved,
  not runtime dependencies. Establish consent, provenance, licensing, and held-out
  evaluation first; consider training only if matching and argument parsing
  prove insufficient.

## Player follow-ups

- Have the player runtime toast a trainer loss whenever a ride is active, not
  only when it auto-pauses a ride in progress. The Player then announces only
  reconnection, and its 2-second guess that separates the rider's own pause
  from the auto-pause (`frontend/rideTimeline.ts`) goes away. Today a trainer
  that drops within 2 seconds of the rider pausing is not announced.
- Tell the Player which workout steps are written in absolute watts (ERG
  files, WorkoutSpec watt targets), so its previews skip intensity as the
  runtime does. Today, at an intensity other than 100 %, the mini HUD's
  "next" preview and the lap table's current ramp row scale those steps
  anyway: a fixed 200 W step at 105 % is previewed as 210 W. The trainer's
  target and the HUD's target line are unaffected.

## Later — routes from outdoor rides

- Reconstruct terrain from an outdoor ride and advance along it using current
  power and the pure motion model.
- Define smoothing, positioning, braking, trainer resistance, reproducible
  recording, and live speed/distance displays before implementing routes.

## Later — adaptive coaching

- Develop and integrate a separate AI planning service as a plan source and,
  when supported, an Activity destination, following
  [the provider direction](PRODUCT.md#provider-direction).
  Plan: [Harness as a Next Up plan source](roadmap-plans/harness-plan-source.md).
- Run the [Harness planning](../backend/tests/e2e/scenarios/harness-planning.md)
  scenario in packaged TrainerPro QA once Harness lists the TrainerPro desktop
  client; live consent, the loopback redirect and Windows sign-in are unverified.
- Move TrainerPro's Harness OAuth client document from
  `harness-cloud.prolabs.space` to a stable TrainerPro-owned origin, so that
  sign-in on other Harness installs doesn't depend on that deployment. Changing
  the client URL needs coordinated Harness and TrainerPro releases.
- Evaluate recommendation quality, privacy, continuity, and operating cost
  before broader distribution.
