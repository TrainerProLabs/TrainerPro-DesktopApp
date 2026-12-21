# TrainerPro behavior specification

**Purpose:** Define current observable behavior and acceptance expectations.
**Audience:** Engineers, reviewers, and testers changing the application.

See [PRODUCT.md](PRODUCT.md) for intent, [architecture.md](architecture.md) for
ownership, and [CONTRIBUTING.md](../CONTRIBUTING.md) for verification rules.

## Application surface

TrainerPro is a dark-theme desktop application with **Workouts**, **Build**,
**Devices**, **Activities**, and **Settings** navigation. Selecting a workout
opens detail; loading it opens the Player; ending a ride opens Summary.
macOS is the validated platform. Windows BLE and installer validation remain
open; Linux is unsupported. Outstanding gates are in [ROADMAP.md](ROADMAP.md).

## Workouts and Next Up

Workouts leads with a horizontally scrollable Next Up rail, then the Library.
Next Up lists active, unfulfilled schedules in local calendar order, followed
by up to three recommendations. Future schedules have no display cutoff beyond
what is cached. Schedules dated before today leave the rail but remain stored.
While Harness is connected, Garmin calendar copies of Harness workouts are
hidden, so each session appears once. A linked Activity fulfills its schedule
once it covers at least 80% of the workout's active time; a ride ended earlier
stays in Activities and leaves the schedule in Next Up.

Each schedule's cutoff and labels use its placement time zone, then its account
zone, then machine-local fallback. Recommendations rank the preceding 180 days
of Activity history by frequency, then recency, excluding already-scheduled
definitions. They show a training-focus tag or a generic structured-ride label.
Both item types share detail and execution; schedule identity follows the ride.

## Library, imports, and authoring

The local Library contains TrainerPro-owned definitions. Provider-scheduled
cache entries remain executable through Next Up but are excluded from local
listing, catalog-entry reuse, and deletion. Each file import and builder creation
creates a new local entry, even when its content matches an existing workout.
Detail offers **Edit** for Library-owned workouts, opening them in Build with
their name and description; saving replaces the same entry in place, so Next Up
and local schedules keep their reference and Activities keep their snapshots.
Edit is unavailable, with the reason shown, for connected-library entries and
for workouts holding content Build cannot represent: free ride, watt or range
targets, cadence ranges, step cues, or a repeat inside a repeat.
Importing ZWO, ERG, or MRC converts to WorkoutSpec and reports warnings without
managing or deleting the original file. A ZWO `IntervalsT`, or a What's on
Zwift `Nx` line, with two or more reps becomes a WorkoutSpec repeat unless a
text event falls in only some of its reps; then, and for workouts imported
before repeats were kept, its steps stay flat.

The opt-in What's on Zwift library has its own tab and normalizes workouts to
WorkoutSpec. Repeated launches reuse an active catalog entry
by source and workout reference, refreshing its content while preserving its ID.
Identical content from different sources or references remains separate. Provider-
scheduled entries are excluded. What's on Zwift uses each workout's source URL,
so collection reordering does not change workout identity. Existing positional
cache entries require an online refresh; previously saved library entries remain
unchanged. Cached content can remain available offline.
Upgrading removes the retired WorkoutPlanner library's settings, credentials, and
cache; workouts already ridden from it remain in the Library as editable local
copies.
Build supports steady intervals, ramps, free ride, and repetitions, with
validation, duration, graph, and estimated metrics before saving. Detail and
Build show relative targets with watts resolved from current FTP.

## Devices

Devices has Smart Trainer, Heart Rate, and Controller slots. **Scan for devices**
starts shared discovery; results are deduplicated and displayed in arrival order.
Trainer and HRM slots support connect, disconnect, and forget. Saved FTMS trainers
and BLE HRMs reconnect in the background. Connecting cancels an active public scan.

Controller input defaults to **Trainer controls**. Wahoo BIKE SHIFT controls share
the trainer link; disabling input never disconnects the trainer. A paired left
Zwift Ride controller carries both handles on one bonded link and overrides
trainer input without automatic fallback. Disconnecting or forgetting the active
paired controller disables input; disconnect retains its pairing. Forgetting an
inactive pairing leaves trainer controls active.

On macOS, riders can use both controls with their right hand while riding or
paused. The front or upper button corresponds to the default position of
the [mini HUD](#mini-hud) in the upper-right corner.

| Action | Wahoo KICKR BIKE SHIFT | Zwift Ride |
|---|---|---|
| Switch Player ↔ HUD | Right top front | Y (top) |
| Pause or resume | Right top rear | B (bottom) |

On Windows, Wahoo left steering and Ride A pause or resume the workout in
the visible Player or mini HUD. All other buttons on each platform are
unassigned, including the directional pad and gear shifters. Controller
loss leaves the ride running. A held button must be released before another
press can act.
Protocol support targets BIKE SHIFT and Ride firmware 1.2.0. Bridged or
separate-side Ride connections, music controls, and virtual shifting are
excluded. Simulators implement the same device contracts but do not establish
physical compatibility or recovery.

## Workout execution

Loading the Player creates a session and snapshots the workout. Controls support
start, pause, explicit resume, skip, end, ERG toggling, and 50–150% intensity.
Steady/ramp power, free ride, cadence targets, and coaching cues are supported.
Right-clicking the graph selects any interval before or during riding. Leaving
an interval and passing over others records skips; revisiting records another
attempt and, when ridden, another activity segment. Skipping while paused advances
without restarting the trainer.

Keyboard controls: `s` to skip, `e` to toggle ERG, `d` to expand or collapse ride
stats, `m` for the mini HUD, and Up/Down for intensity.
Space never starts, pauses, or resumes a ride.

Ride stats (average power, NP, TSS, session EF, calories) sit in one row under
the clocks. Collapsed, the row shows them on a single line; clicking it or
pressing `d` expands it into the large strip, and the choice sticks across
rides.

When the workout completes, the end chime plays and the summary opens.

### Mini HUD

Once a ride has started, **Mini** hides the main window and opens the HUD;
minimizing the main window does the same while riding, and only then. The HUD
is a small transparent window that stays above other apps and shows watts,
rpm, bpm, and the interval clock, which clicks between remaining and elapsed.
That direction is one preference shared with the Player's interval clock:
changing it in either window changes both, and it sticks across rides.
A glyph before the watts says push, ease, or hold against the target (within
5 %), and the rpm cell does the same for a cadence target. A target line under
the cells always shows the interval's target watts, which include intensity,
and its cadence target when it has one; an open interval reads `open` and ERG
off turns the line amber. Inside a repeat block the line's right side shows
the rep, `REP 3 / 9`, counting the innermost repeat when blocks nest. In the
interval's last five seconds, when the clock turns amber, the next interval's
starting watts at the current intensity, or `next open`, replace the rep
there; for absolute-watt (ERG-file) workouts the preview still applies
intensity, which the trainer does not. ERG off and an open interval are named in
the watts label; intensity shows in the control bar. It parks in the screen's top-right corner and can be dragged. The HUD
is a mode, not a second app: closing either window closes or restores the
other, the Dock icon always brings the full window back, and a paired
controller's pause/resume button keeps working. The bar's hide button puts the
HUD away as well, for riders who want TrainerPro out of sight entirely. Hovering reveals a
control bar in a pill below the strip, leaving the cells and target line
uncovered: pause or resume, skip, intensity, ERG, hide, and back to the Player.
The bar stays up while paused, while the trainer reconnects, and after the ride
ends. A coaching cue appears in a caption below the strip, under the bar when
it shows, for its display time; neither moves above the strip when the HUD is
parked at the bottom of the screen. When the workout completes, the HUD turns green with
ride totals for 4 seconds and then gives way to the full window on the
summary; **Open summary** goes there at once. If the activity cannot be saved,
the HUD still gives way to the full window, where the error is shown.
Amber marks something the rider changed (pause, intensity, ERG off), red marks
a sensor problem, and the zone colour appears only on the power number.
Escape, `m`, a double-click, or the bar's back button closes the HUD and
brings the main window back.

On macOS the first handlebar switch from the Player reveals whatever is
behind it. Switching from the HUD to the Player remembers the frontmost
external app and the HUD position for the return press. macOS chooses which
window of that app comes forward. If the app has quit or macOS declines
activation, the HUD stays over the underlying windows.
The HUD can join full-screen video Spaces. Switching leaves playback and
the ride untouched. An explicitly hidden HUD stays hidden.

### Cadence nagger

Off by default. When on, riding an interval with a cadence target at or beyond a
low or high limit nags the rider: the mini HUD shakes, or the Player's rpm
reading does, and a pacer ticks the **target** cadence, one tick per pedal turn
for about 4 seconds, higher when the rider is too slow and lower when too fast.

Limits are 7 rpm either side of the target by default, or a percentage of it. The
first nag comes after 3 seconds off target and repeats every 8 seconds, up to
three times. Nagging ends when cadence is back within 5 % of the target or past
it, and always at least 2 rpm inside the limit, so hovering at a limit neither
restarts nor silences it. Swinging from too slow to too fast starts over.

It never nags while paused, without a cadence reading, or below 30 rpm, which
counts as not pedalling. The first 5 seconds of an interval or after a resume are
quiet, as are an interval's last 7 seconds, which leaves the pacer clear of the
countdown. With the default timing, an interval of 15 seconds or less never nags.

The pacer follows the Player's sound button and stops as soon as the ride pauses
or ends, the interval changes, or the nagger is turned off. Dragging the HUD
cancels a shake, and nothing shakes when the system asks for reduced motion.
**Nag** beside the sound button turns the nagger on or off mid-ride, at once;
from the HUD, return to the Player first. Limits, timing, the maximum, shake,
pacer and volume are in Settings, **Cadence**, which can preview the pacer.

### Player display

The Player shows interval and ride clocks, targets, power, cadence, heart rate,
work, average/normalized power, intensity factor, and training stress.

Displayed power is averaged over three seconds; recording retains unsmoothed
measurements. The graph uses journal samples for ridden power. Prescribed and
ridden cadence share a right-side rpm scale; both scale and trace are hidden when
no cadence is prescribed.
The ride's position is a caret above the graph with a faint full-height line
through the plot; neither covers the traces. Open intervals are hatched, labelled
“open,” and may prescribe cadence.

Trainer-control loss pauses the ride. Recovery restores control and the current
target but requires explicit resume. HRM loss clears only heart-rate data and
never pauses the ride.

## Recording and Activities

A crash-tolerant journal records one-second samples while riding, plus pause,
resume, interval, and session information. Ending replays it, computes summaries
and activity segments, creates FIT, and inserts an Activity. Storage/FIT failures
report an error and preserve the journal whenever recovery is possible.

The FIT file carries the ride and its plan. Records hold power, cadence, heart
rate, and optional speed/distance. Each activity segment becomes a lap with
averages, maxima, Normalized Power, work, and a link to the workout step it rode;
a lap cut short by ending the ride has no link. The workout and its steps are
embedded with the step title, duration, power range (% FTP or watts), cadence
target, and intensity (warm-up, active, rest, cool-down, other). The rider's
weight and FTP are included so consumers can scale zones and W/kg. The trainer
and heart-rate strap known when the workout loads are listed by name and sensor
type, so consumers can tell which strap recorded the heart rate.

FIT records have whole-second timestamps. If journal sampling jitter puts multiple
observations in one FIT second, export keeps the latest actual observation,
including its missing fields and matching motion point. It does not shift times
or average values. The complete journal and summaries computed from it are retained.

Summary offers Save FIT, Generate social media image, connected
Activity-destination upload, and Done, with no browser-import or file-reveal
action. Generate social media image saves a 1080×1350 PNG: the TrainerPro logo, the
date, the workout name without a leading day or date, a graph, and the ride's
totals. The graph draws the prescribed targets as the builder does, with measured
power and heart rate as lines over them. It runs on ridden time, so skipped segments
and pauses are absent, and it omits measurements the ride lacks.

Activities shows date, workout, duration, power, training metrics, and available
HR; it supports FIT reveal, upload, and deletion. A configured export directory
receives an additional FIT copy.

### Estimated indoor speed and distance

Distance recording defaults on for new installations and preserves saved choices.
Loading snapshots the preference and rider weight; legacy journals without it omit
speed/distance. Existing FIT files and upload receipts are unchanged.

The flat-road estimate uses measured power and combined rider/bicycle mass,
including acceleration, drag, rolling resistance, and coasting. Speed starts at
rest. Zero power permits coasting; missing power resets speed without adding
distance. Pauses freeze speed/distance; resume preserves momentum, as do interval,
intensity, and ERG changes.

Samples cover at most the preceding second, bounded by the previous sample and
latest start/resume. Unsampled active gaps of at least two seconds reset momentum;
paused time does not count. Missing time and time after the final sample add no
distance; overlapping samples receive no double credit. Boundary-spanning distance
is apportioned to activity segments. FIT records, laps, and session totals share
one estimate. Average speed includes all timer time, including coasting and missing
measurements; zero-duration averages are absent. Live speed/distance is not displayed.

## Settings and connections

Settings manages FTP, weight, distance recording, the cadence nagger, FIT export, libraries,
and provider connections. [Integrations](integrations.md) defines account setup,
inbound Garmin and Harness schedules, Garmin and Harness sign-in, manual Garmin
uploads, and disconnect behavior.
The builder never publishes calendars.

## Failure behavior

Parse failures identify unsupported content. Bluetooth permission, adapter,
compatibility, refused-control, and lost-control failures remain distinguishable.
Provider errors expose sync health; invalid credentials direct riders to Settings
without revealing secrets. Commands provide stable error codes and readable
messages; asynchronous runtime outcomes use the shared toast path.

## Workout timeline

During a ride the left panel is a lap table: one row per finished interval
attempt, then the current interval, then the intervals to come, with the target
and the attempt's average watts, rpm, and bpm. The current row is outlined and
shows averages so far; upcoming rows show targets only. Ramps read
`start→end`, open intervals `open`, skipped attempts carry a Skipped tag and
ridden-of-planned time, re-ridden intervals an ordinal (`2nd`), missing
readings `–`, and a current target moved by intensity names the percentage.
Watts take the zone colour. A repeat block gets a title naming one rep's steps
(`9 × Interval + Recovery`), its progress (`rep 3 of 9`, `done`, or `9 reps`)
and one bar per rep. Only the rep being ridden lists its rows; the reps before
it fold into one row with the duration-weighted average watts of the block's
hardest step, and the reps after it into one row with their planned time.
A block the rider is not in folds whole. Clicking a fold lists its rows until
clicked again, for the rest of the ride; a Go To into a folded rep makes it
the rep being ridden. A block holding a nested repeat lists its own rows,
while the inner blocks fold. The list keeps the current row in view unless the
rider scrolls away. A midpoint handle collapses the panel; the choice persists
across rides. Command failures, the runtime's trainer-loss pause, a trainer
loss during the rider's own pause, trainer reconnection, and workout text cues
show as toasts; a cue stays for its display time.
