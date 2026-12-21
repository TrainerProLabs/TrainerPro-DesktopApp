# TrainerPro architecture

**Purpose:** Define technical ownership, dependency boundaries, and major flows. **Audience:** Engineers changing application structure or cross-component behavior.

Observable behavior belongs in [SPEC.md](SPEC.md), product vocabulary and direction
in [PRODUCT.md](PRODUCT.md), and the workout format in [WorkoutSpec/1](workout-spec.md).

## System map

```mermaid
flowchart TD
    UI[React screens + Zustand] -->|typed Tauri IPC| APP[Backend application layer]
    APP --> DB[(SQLite)]
    APP --> FILES[Session journals + FIT files]
    APP --> ADAPTERS[Provider application adapters]
    ADAPTERS --> INTEGRATIONS[tp-integrations: Garmin and Harness protocols]
    APP --> CORE[tp-core]
    APP --> HUB[Device hub + role owners]
    HUB --> MANAGER[tp-ble DeviceManager]
    MANAGER --> CONNECTIONS[Connection traits]
    CONNECTIONS --> BLE[BLE drivers]
    CONNECTIONS --> SIM[Simulators]
```

## Ownership boundaries

- **`tp-core`** owns WorkoutSpec validation/compilation, the workout engine, journal replay,
  metrics, motion calculation, and FIT encoding/decoding. It is deterministic and pure:
  no I/O, async runtime, BLE, Tauri, or wall-clock access.
  The reader accepts bytes and returns validated activity records, laps and timer
  events with explicit units. It keeps missing fields distinct from zeros and
  normalizes running cadence to both-feet steps/minute. Applications own artifact
  storage, provider identity checks, imports and sample-support analysis policy.
- **`tp-ble`** owns transport contracts, drivers, scanning, and simulators.
  `DeviceManager` serializes adapter initialization, scan cancellation, and
  connection setup. Established links operate concurrently.
- **`tp-integrations`** owns the concrete Garmin and Harness HTTP clients, including
  Harness OAuth discovery, PKCE and the loopback callback listener,
  provider payloads, and protocol errors. It has no dependency on TrainerPro's
  domain model, desktop shell, database, or credential vault.
- **Backend** owns Tauri commands/events, clocks, runtime orchestration, provider
  application adapters, credentials, persistence, and activity artifacts. SQL
  stays in focused `database` modules. WorkoutSpec conversion, sync policy, and
  library-source clients remain here. The `tp-app` library builds managed state
  from an `AppEnvironment` (data directory, vault service, provider origins);
  the binary supplies production values, and the `backend/tests/scenario_*.rs`
  suites supply loopback provider stubs. `register` installs the plugins and the
  one IPC command list for both the binary and the scenarios, which call the
  commands on Tauri's mock runtime.
- **Frontend** owns presentation and transient interaction state. It hydrates
  through commands and receives ongoing state through events. Rust serialization
  and `frontend/ipc.ts` form one interface and change together.

## Workout ownership and persistence

SQLite is authoritative for workout definitions, schedules, provider connections,
source caches, and the Activity index. WorkoutSpec JSON is the stored semantic definition;
ZWO, ERG, MRC, and provider payloads are boundary formats.

```text
WorkoutSpec -> validate, compile, snapshot -> ExecutableWorkout
                  -> WorkoutSession -> record, finalize -> Activity
```

A ScheduledWorkout references a definition but owns placement and provider
identity separately. Provider-scheduled definitions are executable cache entries,
excluded from local Library listing and catalog-entry reuse. Cloning creates an
independently owned local definition. Activities retain the workout snapshot and
optional schedule identity, so subsequent edits cannot rewrite history.

Library sources share a descriptor registry and normalize into
`WorkoutSpec`. Scheduled sync has its own account identity, bounded
reconciliation, and disconnect lifecycle; it does not use that registry.

## Provider operations

The backend capability dispatcher owns the provider catalog, connection views,
capability validation, and application operations. The frontend consumes this
catalog; sign-in forms bind to provider-specific authentication commands.

Clients own authentication protocols and transport. Backend adapters convert
provider data, persist credentials, and coordinate accounts. Account mutations
and capability operations share one guard per provider. Garmin's private browser
attempt has a transient owner with attempt-scoped cancellation; remote pages have
no application IPC permissions. SQLite and the bundle-scoped OS vault hold
account metadata and credentials. Authentication state is not a network probe.

Activity transfer resolves the immutable FIT artifact, checks the account-scoped
receipt, invokes the destination, and records only a confirmed remote Activity ID.
Uploads and local deletion share a transfer guard, acquired before the provider
guard. Reconnection preserves receipts; local deletion cascades only local receipts.

The backend persists rotated Garmin and Harness tokens before uploads or schedule reads. Recording and
finalization do not depend on provider availability. Upload behavior belongs in
[Integrations](integrations.md#garmin-connect).

## Next Up and schedule sync

Next Up is computed from active schedules and Activity-derived recommendations,
never persisted. Cached results are available before refresh, and each source
reports its own outcome. Refresh windows use the account time zone; schedule
projection uses placement zone, then account zone, then machine-local fallback.

Garmin fetches bounded calendar windows through `tp-integrations`.
Garmin resolves each distinct referenced definition once before cache reconciliation.
Harness pages its current schedule for a bounded window and already supplies
WorkoutSpec, which the backend validates; its revision is the external revision.
The backend maps structured workouts to WorkoutSpec before transactionally updating
definitions and schedules. External event identity is scoped to the provider connection.
Reconciliation and cache behavior belong in [Integrations](integrations.md).

## Devices and player

`TrainerConnection`, `HeartRateConnection`, and `StandaloneControllerConnection`
separate hardware from application policy; simulators implement the same contracts.
Stable Trainer and HRM role owners manage reconnect policy and replace connections
while consumers retain their state and measurement subscriptions. A retained
object does not prove connectivity: `DeviceStatus` is authoritative, driven by
adapter disconnect events for BLE link loss.

The Controller selects borrowed trainer controls or an owned standalone connection.
Wahoo input uses the FTMS notification pump; the Controller never owns or retries
that peripheral. Ride owns its direct BLE lifecycle. Source metadata travels in
the owner state stream. Transient input carries its generation. A held button
stays blocked across a disconnect until the current generation reports a
release. The Player and mini HUD share button mappings. Only the visible
window dispatches pause/resume. On macOS the Player stays mounted across HUD
creation and dismissal, so it alone tracks the view switch button. The HUD
backend checks the live session and window visibility on the main thread and
handles the round trip to the previous app.

The pure engine consumes runtime-supplied events and returns actions. The runtime
owns ticks, trainer effects, keep-alive, measurement aggregation, journal writes,
and UI events. Trainer-control failure pauses execution; recovery
reapplies control and targets but requires explicit resume. HRM failure affects
only heart-rate data. Segment finalization distinguishes completion from skip so
recording and the Player's lap table share one transition source; the same
per-segment accumulator supplies the current interval's running averages in
`PlayerState`.

Cadence nagging is decided once, by a pure rule in `tp-core` that the runtime
steps on each riding tick; the engine never sees measurements. The resulting
`cadence_nag` event reaches both windows. The main window plays the pacer even
while the HUD hides it, scheduling every tick ahead on the audio clock because
timers in a hidden window may be throttled. The HUD asks the backend, which owns
its window geometry, to shake it. Saving settings also updates the nagger of a
ride in progress; a ride otherwise keeps the settings it loaded with.

One tick of the rule; [SPEC.md](SPEC.md#cadence-nagger) owns the values:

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
    SIDE -->|no| RECOVERED{"Back within 5 % of target,<br/>or past it?"}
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

## Recording and Activity finalization

Loading the Player creates a session ID and snapshots the workout. Samples and
control events append to a crash-safe JSONL journal. Ending replays it, computes
summaries and activity segments, writes FIT, and inserts the Activity.
Journal-first recording preserves recovery and deterministic finalization.

Motion replay uses the snapshotted distance preference and rider weight. The pure
calculation owns energy and accumulated distance; speed derives from energy.
FIT records, laps, and session totals consume one shared motion trace. Recording
skips missed ticks; replay bounds sample durations to prevent overlapping credit.
