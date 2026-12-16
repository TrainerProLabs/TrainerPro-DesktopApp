# Cadence nagger

**Purpose:** Propose an optional nag that shakes the mini HUD and ticks the target cadence when the rider drifts off it.
**Audience:** The maintainer approving the feature, and whoever implements and reviews it.
**Status:** Approved

## Outcome

Riders miss cadence targets because the only cue is a small glyph and word in the
HUD's rpm cell; the full Player has no off-target cue at all. With the nagger on,
pedalling too slowly or too fast shakes the display and plays a few seconds of
ticks at the target cadence, so the rider can match the beat without looking.

## Acceptance criteria

- [ ] Cadence at or beyond the low or high limit for the first-nag delay causes one
      nag with the right direction. It repeats at the chosen interval and stops at
      the chosen maximum. Checked by `tp-core` tests and a simulator scenario.
- [ ] Nagging ends only once cadence is back within 5 % of target, so hovering at a
      limit neither restarts nor silences it. Checked by `tp-core` tests.
- [ ] Nothing nags when the setting is off, the interval has no cadence target,
      cadence is missing or below 30 rpm, the ride is not in progress, or during
      the quiet periods below. Checked by `tp-core` tests and the scenario.
- [ ] The HUD shakes and returns to exactly where it was, without taking focus from
      the app in front. Dragging it cancels the shake, and reduced motion prevents
      it. Checked in packaged QA.
- [ ] The pacer ticks once per pedal turn at the target cadence for about 4 s, higher
      when too slow and lower when too fast, including while the main window is
      hidden. Checked by a frontend test of the tick schedule and in packaged QA.
- [ ] Muting, pausing, changing interval, ending the ride, or turning the nagger off
      silences ticks already playing. Checked by a frontend test.
- [ ] Settings survive a restart, out-of-range values are clamped, and new and
      upgraded profiles start with the nagger off. Checked by backend tests.
- [ ] The rider can turn the nagger off from the Player mid-ride, with immediate
      effect. Checked by the scenario.

## Out of scope

- Power or heart-rate nags.
- Other motions or sounds.
- Using a prescribed cadence range as the limits: ranges already compile to their
  midpoint ([WorkoutSpec](../workout-spec.md)).
- Recording nags, or per-workout nag settings.

## Design

### Deciding when to nag

A new pure `cadence_nag` module in `tp-core` owns the rule. It takes elapsed time,
target, cadence, and time left in the interval, and returns a nag with a direction
or nothing. It stays out of `Engine`, which never sees
measurements, and out of the frontend, where two windows would each decide.

- Before the first nag, only time at or beyond a limit counts. Once nagging, time
  counts until recovery. Recovery or a change of direction clears the count.
- Recovery is within 5 % of target, matching `HUD_ON_TARGET_TOLERANCE` in
  `frontend/miniHud.ts`, and always at least 2 rpm inside the limit.
- It is quiet for the first 5 s of an interval and after a resume, so the rider can
  settle, and for the last 7 s: the 4 s pacer must finish before the 3 s countdown
  (`COUNTDOWN_LEAD_S`). With the default timing, an interval of 15 s or less
  therefore never nags, which is accepted: a nag that late cannot help.

`backend/src/player_runtime.rs` calls it on the engine tick while riding, and resets
it on pause, interval change, and trainer loss. It uses the runtime's
unsmoothed cadence; the first-nag delay absorbs noise.

One engine tick, while riding:

```mermaid
flowchart TD
    TICK([Engine tick while riding]) --> USABLE{"Nagger on, target set,<br/>cadence 30 rpm or more?"}
    USABLE -->|no| CLEAR["Clear direction and count"]
    USABLE -->|yes| SETTLE{"First 5 s of the interval<br/>or after a resume?"}
    SETTLE -->|yes| CLEAR
    SETTLE -->|no| ENDING{"Last 7 s of the interval?"}
    ENDING -->|yes| QUIET([No nag])
    ENDING -->|no| SIDE{"At or beyond a limit,<br/>in a new direction?"}
    SIDE -->|yes| START["Clear count, set direction:<br/>too slow or too fast"]
    SIDE -->|no| RECOVERED{"Back within 5 % of target?"}
    RECOVERED -->|yes| CLEAR
    RECOVERED -->|no| COUNTS{"At or beyond the limit now,<br/>or already nagged?"}
    COUNTS -->|no| QUIET
    COUNTS -->|yes| ADD["Add this tick to time off target"]
    START --> ADD
    ADD --> MAX{"Maximum nags reached?"}
    MAX -->|yes| QUIET
    MAX -->|no| DUE{"First-nag delay or<br/>repeat interval reached?"}
    DUE -->|no| QUIET
    DUE -->|yes| NAG([Nag: too slow or too fast])
    CLEAR --> QUIET
```

### Interfaces

Rust and `frontend/ipc.ts` change together:

| Interface | Change | Producer → consumers |
|---|---|---|
| `Settings` | Add `cadence_nag` | `app_state.rs` → `SettingsScreen.tsx`, `Player.tsx`; `Libraries.tsx` passes it through |
| `cadence_nag` event | New: `direction`, `target_cadence_rpm`, `shake_enabled`, `pacer_volume_pct` (null when the pacer is off) | `player_runtime.rs` → `Player.tsx`, `MiniHud.tsx` |
| `shake_mini_hud` command | New | `commands/mini_hud.rs` ← `MiniHud.tsx` |
| `PlayerCommand::SetCadenceNag` | New, internal | `commands/settings.rs` → `player_runtime.rs` |

The event carries what each window needs because the HUD window does not load
settings.

| `cadence_nag` field | Default | Range |
|---|---|---|
| `enabled` | false | |
| `limit_unit` | `rpm` | `rpm`, `percent` |
| `below_target_rpm`, `above_target_rpm` | 7 | 3–25 |
| `below_target_pct`, `above_target_pct` | 10 | 3–25 |
| `first_nag_delay_s` | 3 | 1–10 |
| `repeat_interval_s` | 8 | 5–30 |
| `max_nags` | 3 | 1, 3, 5, or null for no limit |
| `shake_enabled`, `pacer_enabled` | true | |
| `pacer_volume_pct` | 60 | 5–100 |

It is one JSON value in the existing `settings` table, so the schema is unchanged;
a missing or unreadable value means defaults. The minimum repeat is longer than the
pacer, so ticks never overlap. `update_settings` also forwards the value to an
active ride, because a rider must be able to stop a nag at once.

### Shake

The HUD window is exactly the size of its strip, so shaking only the contents would
clip them. `commands/mini_hud.rs`, which owns the window's geometry, moves it up to
10 px sideways for about half a second and restores it, stopping if the position is
not the one it last set (a drag). The HUD requests the shake because only the
webview knows the reduced-motion preference.
In the full Player the rpm reading shakes instead, through CSS.

### Pacer

`frontend/sounds.ts` gains the pacer and a way to stop it. It schedules all ticks
ahead on a Web Audio clock, because timers in a hidden window can be throttled.
Only the main window plays it: that is where Start unlocks audio and where the
countdown already plays. It obeys the existing sound toggle.

A tick is a 60 ms triangle sweep from 1650 to 1250 Hz over a quieter 50 ms sine
sweep from 620 to 480 Hz. Frequencies are multiplied by 1.2 when the rider is too
slow and by 0.8 when too fast.

### Controls

A **Cadence** tab in Settings holds the fields above, with buttons that preview the
pacer in each direction. The Player hides navigation during a ride, so Settings is
out of reach; a toggle beside the sound button flips `enabled` there. From the HUD
the rider first presses `m` to return to the Player.

`docs/SPEC.md` and `docs/architecture.md` are updated in the same pull request.

## Test strategy

- `crates/tp-core/tests/cadence_nag.rs`: both directions, rpm and percent limits,
  hovering, recovery, crossing from slow to fast, quiet periods, and the maximum.
- `backend/tests/scenario_cadence_nag.rs`: the simulated trainer pedals at about
  88 rpm, so a fixture in `testdata/workouts/` with targets of 100, 75, and 88 rpm
  gives too slow, too fast, and on target. It also covers turning the nagger off
  mid-ride, saved settings, and clamping.
- Frontend tests: tick times at several targets, silence when muted, and stopping.
- A new `backend/tests/e2e/scenarios/cadence-nag.md`, run in packaged TrainerPro QA,
  covers the shake, focus, dragging, and sound with the main window hidden.
- Still manual: a real trainer's cadence, and Windows.

## Risks

- **Sound from a hidden window is unproven.** [The roadmap](../ROADMAP.md) still lists
  the end chime from a hidden main window as unverified, and the pacer depends on the
  same path. Prove it in packaged QA before building the rest; if it fails, this
  plan needs revising.
- **Moving a window may stutter**, particularly on Windows. The shake has its own
  switch.
- **Stale cadence** must not nag after trainer loss. The runtime already clears the
  reading, and the reset clears the count.
- **The 5 % and 3 s values live in both Rust and TypeScript.** Each constant names
  its counterpart in a comment.
