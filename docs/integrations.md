# Provider integrations

**Purpose:** Explain connected-account capabilities and behavior.
**Audience:** Riders and contributors working with planning and Activity services.

Manage accounts in **Settings → Connections**. Each provider exposes only the
capabilities TrainerPro supports:

| Provider       | Capability                                                              | Connection             |
| -------------- | ----------------------------------------------------------------------- | ---------------------- |
| Garmin Connect | Read scheduled cycling workouts; upload completed Activities on request | Garmin browser sign-in |
| Harness        | Read scheduled cycling workouts                                         | Harness sign-in in the system browser (OAuth) |

Credentials live in the OS credential manager, isolated between TrainerPro and
TrainerPro QA. Connection status reflects locally available credentials; it does
not guarantee the provider is reachable. One provider's failure does not hide
other connections. Workout libraries use a separate workflow.

Upgrading from an older version removes retired-provider connections, synced
workouts, and stored credentials. Recorded Activities and independently owned
local copies remain available. If the credential store is inaccessible, credential
removal retries on a later launch.

## Harness

Harness is TrainerPro's AI coaching service. It owns training context, plan
generation and schedule changes; TrainerPro reads the result.

### Connection

Choose **Sign in to Harness** to open Harness sign-in in the system browser.
TrainerPro uses OAuth with PKCE and a one-time `127.0.0.1` loopback redirect,
requesting `openid offline_access coach` for the `<origin>/mcp` resource. The
client identity is the fixed CIMD document
`https://harness-cloud.prolabs.space/oauth/trainerpro-desktop.json`, which Harness
must list in `HARNESS_OAUTH_CLIENTS`. **Cancel sign-in** or a ten-minute timeout
ends an abandoned attempt. The account is the OIDC subject of the sign-in; another
account requires disconnecting first.

Access tokens last ten minutes. The rotated refresh token is stored in the system
credential manager before each schedule read. A 401 or rejected refresh token
removes local credentials and shows **sign in required**; a 503 means Harness could
not verify the grant and is reported as a transient sync error. Harness grants
lapse after 90 days without use or 365 days after consent, and disconnecting
TrainerPro on the Harness website revokes access immediately.

TrainerPro talks to `https://harness-cloud.prolabs.space`. Debug and TrainerPro
QA builds read `TRAINERPRO_HARNESS_ORIGIN` to target another Harness deployment,
such as a `./deploy/local` tunnel; release builds ignore it. Sign-in on any
deployment still depends on the production-hosted client document.

### Scheduled cycling workouts

Sync runs after connection, once when Workouts first opens, and through **Refresh**
or **Sync now**. It reads every page of Harness's current schedule
(`GET /api/v1/scheduled-workouts?view=current`) from today through three days
ahead. Harness supplies WorkoutSpec/1, which TrainerPro validates
with `tp-core` without conversion. The Harness workout ID is the schedule identity
and its revision is stored as the external revision, so moves and revisions update
the cached schedule in place. Timed workouts keep Harness's local time and zone;
all-day workouts use the machine's local zone.

Running, strength and other non-cycling sessions are skipped without a sync issue.
A cycling session whose definition is missing or invalid is reported as an issue
and keeps its last good cached copy. Cancelled workouts, and workouts missing from
a complete read, are retired. A failed or partial read preserves the cache.
Cached workouts execute offline; workouts more than three days ahead are not
cached. Provider edits cannot change loaded rides or Activity snapshots.

Harness also delivers cycling workouts to a linked Garmin calendar, ending each
Garmin description with a `Harness delivery <id>` line. While Harness is connected,
Next Up hides Garmin workouts carrying that line, so each session appears once.
Identity comes from that provenance marker, never from equal content; the Garmin
copies stay stored and reappear if Harness is disconnected.

Disconnecting removes local tokens and retires Harness schedules while preserving
local copies and Activities. It does not revoke the grant on Harness; remove it on
the Harness website. TrainerPro never writes plans, completions or Activities to
Harness.

Automated tests use in-process stubs serving synthetic contract fixtures in
`testdata/providers/harness/`, both for the client and for backend scenarios that
run sync alongside Garmin through the application's commands. Live sign-in, schedule reads and Windows behavior
remain manual validation boundaries; see the
[Harness planning scenario](../backend/tests/e2e/scenarios/harness-planning.md).

## Garmin Connect

### Connection

Choose **Sign in to Garmin** to open Garmin's website in a compact, resizable
private browser window. Enter passwords, verification codes, and browser challenges
on Garmin's page. Successful sign-in returns to TrainerPro automatically; closing
the window or choosing **Cancel sign-in** cancels the attempt. TrainerPro verifies
the account and retains session tokens in the system credential manager. Rejected
or expired refresh credentials require signing in again. Rate limits are reported
without repeated login attempts or a password-login fallback.

The desktop browser path has passed a user-operated macOS QA sign-in and reconnect
check. This does not establish Windows sign-in or general provider availability.
The shared Rust client's explicit browser-ticket exchange remains available to
Harness; neither application imports cookies from the user's normal browser.

The connection supports Garmin's `.com` service through an unofficial Web
integration. Garmin may change its behavior independently of TrainerPro.
Manual FIT export remains available. If Garmin requires account setup or upload
consent, complete it on Garmin Connect; TrainerPro never grants it for you.

### Shared client wellness reads

The shared Rust client can request daily summaries, sleep, HRV, respiration
and Training Readiness for Garmin calendar dates. Day and range reads preserve
the provider JSON, including gaps and multiple assessments on a date. Callers
split sleep history into windows of up to 28 days and own consent and
interpretation. The desktop app does not request or save these readings.

### Scheduled cycling workouts

Garmin also supplies scheduled workouts to Next Up. Sync runs after connection,
once when Workouts first opens, and through **Refresh** or **Sync now**. The window
covers seven days before through 42 days after today. Garmin calendar dates remain
all-day dates; the account time zone is used when available, otherwise the machine's
local zone. This connection currently provides no Garmin account time-zone metadata.

Supported prescriptions have timed cycling steps, fixed repeats, explicit watt or
%FTP targets and ranges, optional cadence targets, free ride, and step instructions.
Relative targets remain relative to TrainerPro FTP. Garmin's unit metadata distinguishes
percentages from watts; values are never guessed from magnitude. Target ranges keep
their semantic bounds and use the existing player's midpoint rule during execution.
HR targets, unresolved zone numbers, distance/lap-button conditions, and unfamiliar
step semantics are reported as unsupported. Daily suggestions and separate Coach-plan
discovery are outside this integration.

Occurrences have separate identities from reusable definitions. Refreshes update
cached occurrences and retire missing events only after complete calendar and detail
reads. Failed reads preserve the cache; conversion issues preserve the affected
workout and appear in sync status. Cached workouts execute offline and stay outside
the Library. Provider edits cannot change loaded rides or Activity snapshots.

A bounded macOS QA check verified live timed-cycling import with repeated watt
targets, duplicate-free refresh, cached loading after a restart with provider
requests blocked, simulated target transitions, and local Activity/FIT creation.
Intervals were skipped to shorten the ride. Live calendar edits/removals, account
switching, and Windows behavior remain separate validation boundaries.

Disconnecting retires Garmin-owned schedules and cached definitions while preserving
local copies, Activities, and upload receipts. TrainerPro never creates, edits, moves,
or deletes Garmin calendar entries or workout definitions.

### Activity uploads

Choose **Upload to Garmin** in Summary or Activities to send the original FIT
file. Once Garmin has created the Activity, TrainerPro names it after the
workout and sets its description from the workout's description; if that
second step fails the upload still counts and a warning says the default
"Indoor Cycling" title was kept. The Activity's time is the rider's local time
at the start of the ride. Uploads are manual; there is no automatic queue or
retry. Health-data reads are unsupported. Garmin may forward uploaded rides
to linked services such as Strava, depending on account settings.

**Uploaded to Garmin** appears only after Garmin confirms the created Activity.
TrainerPro waits for processing when necessary without resending the file.
Confirmed uploads are remembered per Activity and Garmin account and cannot be
sent again. Reconnecting the same account retains its upload markers; a different
account has separate history.

A timeout, unrecognized response, or incomplete processing leaves acceptance
uncertain. Check Garmin Connect before explicitly retrying. Duplicate responses
are reported separately and do not create a successful upload marker.

Disconnecting removes local session credentials but preserves Activities and
upload history; it does not revoke tokens at Garmin. Deleting a local Activity
removes its local artifacts and upload record, never the Activity in Garmin.

### Shared activity reads

The shared client provides bounded activity discovery, summary, lap, chart-detail,
and original-file reads for Harness, not desktop history sync. Date-filtered pages
use Garmin calendar bounds; callers pad them and filter UTC timestamps. Operations
read one bounded response without pagination or hidden retries, never forward
credentials through redirects, and preserve original bytes. Callers own encrypted
credentials, refresh serialization, provenance, ZIP/FIT verification, and persistence.

The shared client also provides explicit cycling FTP and running lactate-threshold
and latest running/cycling VO₂ max response reads for Harness. VO₂ max reads
accept an explicit as-of calendar date and preserve the raw response. These do
not add desktop health-data reads; Harness owns
observation validation, dates, encrypted connection storage, and retained provenance.

### Shared workout protocol

The shared Rust client supports timed cycling/running-workout creation, read-back,
calendar placement, discovery, and removal operations for Harness's administrator
rehearsal. Workout authoring and calendar writes are not exposed by the desktop application;
bounded schedule and definition reads also support desktop planning. The caller owns
approval, persistent receipts, account coordination, and reconciliation; protocol
writes are sent once. Timed steps, repeats, open targets, custom pace ranges and
custom heart-rate ranges are supported for running; cycling authoring supports
timed steady/free steps, fixed repeats, watt/%FTP ranges and optional cadence.
Any timed step may carry Garmin step notes of up to 512 characters, which
read-back verification compares exactly. Cycling authoring, heart-rate targets
and step notes remain automatically tested but live-unverified. A bounded Harness live check verified running-workout creation/read-back and
calendar placement, and provider cleanup. Device receipt remains unverified because
the test account had no paired device. Mocked tests do not establish provider
availability or device receipt.
