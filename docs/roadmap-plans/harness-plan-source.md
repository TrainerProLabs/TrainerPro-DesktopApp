# Harness as a Next Up plan source

**Purpose:** Connect TrainerPro to a Harness account and sync its scheduled
cycling workouts into Next Up.
**Audience:** Maintainers reviewing or implementing the desktop and Harness changes.
**Status:** Approved

## Outcome

Today Harness workouts reach TrainerPro only indirectly: Harness writes them to
the Garmin calendar, and TrainerPro then reads them from Garmin. With this
change a rider signs in to Harness from **Settings → Connections**, and the
workouts Harness schedules appear in Next Up directly, already in WorkoutSpec,
without the Garmin step. This is the "AI planner as plan source" capability in
[PRODUCT.md](../PRODUCT.md#provider-direction) and serves the adaptive-coaching
item in the [roadmap](../ROADMAP.md#later--adaptive-coaching).

## Acceptance criteria

- [ ] **Sign-in.** Settings → Connections lists Harness with the Planning
  capability only. Signing in opens the system browser, completes OAuth with
  PKCE and a loopback redirect, and shows the connected account. Cancel and
  closing the browser are handled. *Check:* an IPC test with the stub
  authorization server, and a packaged QA sign-in.
- [ ] **Sync.** **Sync now**, connecting, and first opening Workouts each read
  the window `HARNESS_SYNC_LOOKBACK_DAYS` (7, matching Next Up's
  missed-workout visibility, so that cancellations clear) through
  `HARNESS_SYNC_LOOKAHEAD_DAYS` (3), following every page. Cycling
  workouts become provider-owned schedules with the date, local time and time
  zone Harness supplied. *Check:* a stub-server test on the public sync
  function.
- [ ] **Updates and cancellations.** A new revision updates the cached schedule
  in place. A move updates the date. A workout that is cancelled or missing
  from a complete window read is retired. *Check:* a reconciliation test with
  revisions 1→2, a moved date and a cancellation.
- [ ] **Other sports.** Running and strength workouts are skipped without a
  sync issue. A cycling `workout_definition` that fails `tp-core` validation
  becomes a per-workout sync issue, and the other workouts still sync.
  *Check:* a stub-server test.
- [ ] **Failures keep the cache.** If `harness-cloud.prolabs.space` is
  unreachable or erroring, TrainerPro still starts, rides, records and syncs
  Garmin normally. Only Harness sign-in and sync fail, with a Harness sync
  error in Connections. A network error, timeout, 5xx, or incomplete page
  sequence keeps the last-good schedules and records a sync error. A 401
  or a rejected refresh token marks the connection Needs sign-in. A 503
  (Harness can't verify grants right now) is transient and never signs the
  rider out. *Check:*
  stub-server tests.
- [ ] **Credentials.** Tokens live in the OS credential store under the
  bundle-scoped service (`harness:<connection_id>`). A rotated refresh token
  is persisted before it is used. Disconnecting removes the tokens and retires
  the Harness schedules, while Activities and local copies stay. *Check:* a
  backend test plus the QA scenario.
- [ ] **Offline and snapshots.** Cached Harness workouts execute offline, and a
  later Harness edit does not change a loaded ride. *Check:* the QA scenario.
- [ ] **Docs.** [integrations.md](../integrations.md) and
  [architecture.md](../architecture.md) describe the Harness connection, and
  PRODUCT.md no longer calls the AI planner "future".

## Out of scope

- Uploading Activities to Harness. Harness has no upload endpoint; Activities
  keep reaching it through Garmin.
- Writing plans back to Harness, including showing completion or editing
  schedules from TrainerPro.
- Removing Harness workouts that also arrive through Garmin. Both copies show
  and riders are told to use one source (see Risks).
- Revoking the Harness grant on disconnect. The grant stays listed on the
  Harness website until the rider removes it there, or until it expires after
  90 days without use.
- A Library tab or catalog view. The WorkoutPlanner library stays as it is.
- Self-service API tokens, and any Harness feature beyond the client
  registration below.

## Design

### Dependency: Harness client registration (Harness PR)

Harness accepts a delegated token only from a client whose exact HTTPS CIMD
URL is listed in `HARNESS_OAUTH_CLIENTS` (`deploy/compose.oauth.yaml`, which
is a reviewed source change). The Harness PR has to:

- add the URL of a TrainerPro desktop CIMD document to the list. The
  document describes a public client with no secret,
  `token_endpoint_auth_method: none`, a `http://127.0.0.1/callback` redirect
  (Logto ignores the port for loopback), the `authorization_code` and
  `refresh_token` grants, and the `code` response type;
- make `harness-admin seed-demo` save 3–4 scheduled workouts through the
  normal plan-save path, dated from the setup day, and safe to rerun;
- generate contract fixtures from the real router and a seeded database, with
  a drift check in `pnpm dev:check`. They cover the discovery metadata, a
  multi-page `view=current` walk and an empty page, cycling (watts and %FTP),
  running and strength workouts, a revision bump, and 400, 401, 403 and 503
  bodies with `www-authenticate`;
- add a cargo test of `/v1/scheduled-workouts` with a delegated JWT, using the
  existing mock Logto provider;
- extend `pnpm dev:test:oauth` (real Logto in Docker, no internet) with a
  loopback CIMD client shaped like TrainerPro's. It covers PKCE on a random
  port, `/api/v1` paging through the gateway, refresh, a 401 for an unlisted
  client, and a cutoff after disconnect.

Harness adds no new runtime auth mode. This plan cannot ship to riders until
that PR is deployed.

### Wire contract (consumed, unchanged)

- **Discovery.** `GET <origin>/.well-known/oauth-protected-resource/mcp` names
  the authorization server, which then serves its OIDC metadata.
- **Token request.** Scopes `openid offline_access coach`. The resource and
  audience are `<origin>/mcp`, which is what Rust checks
  (`crates/harness/src/auth/delegation/logto.rs`) even for `/api/v1` calls.
  Access tokens last 10 minutes.
- **List.** `GET <origin>/api/v1/scheduled-workouts` with `view=current`, plus
  `start_date`, `end_date` and `timezone` (machine zone), `limit=100`, and the
  `after` cursor until `next_cursor` is `null`. The current view returns only
  `state = scheduled`, so the API reports a cancellation by leaving the
  workout out. Retiring what is missing from the window is the TrainerPro
  reconciliation step (`remove_missing_in_window`).
- **Workout fields.** The external event ID is `id` and the external revision
  is `revision`. Placement comes from `data.date`, `data.local_time` and
  `data.timezone`. `data.sport` selects cycling. The definition is
  `data.workout_definition`, which is already WorkoutSpec/1, so there is no
  conversion layer as with Garmin.

### Ownership

- **`crates/tp-integrations/src/harness.rs`** (new module, not a new crate)
  owns OAuth discovery, the PKCE helpers, the token exchange and refresh, the
  paged schedule read, payload types and a `HarnessError`. Like Garmin, it has
  no TrainerPro domain or vault dependency.
- **`backend/src/commands/harness.rs`** owns the sign-in attempt: a one-shot
  `127.0.0.1:0` listener, a `state` check, cancellation scoped to the attempt
  (the same shape as `commands/garmin/browser.rs`), opening the browser with
  `tauri-plugin-opener`, the keyring entries, token rotation, and the
  `refresh` and `disconnect` adapters.
- **`backend/src/harness_sync.rs`** owns window validation and transactional
  reconciliation through the existing
  `database::scheduled_workouts::{upsert_synced, remove_missing_in_window}`
  and `provider_connections` sync status. It stays separate from
  `garmin_sync.rs` because the two differ in identity (revisions), conversion
  and time placement. That follows AGENTS.md: similar code is not a reason to
  unify.
- **`backend/src/commands/providers.rs`** gets a `PROVIDERS` entry
  (`id: "harness"`, `capabilities: [Planning]`) and Harness arms in
  `list_provider_connections`, `refresh_provider_plans` and
  `disconnect_provider`. These go through the existing per-provider
  `ProviderOperations` guard. There is no new connector abstraction.
- **Account identity.** `external_account_id` is the `sub` of the OIDC ID
  token from the code exchange, because Harness's `/v1/account/status` returns
  no account identifier. Reconnecting with a different `sub` follows the
  existing account-switch lifecycle.
- **Base URL.** The production origin `https://harness-cloud.prolabs.space` is
  a named constant. Debug and QA builds may override it with the
  `TRAINERPRO_HARNESS_ORIGIN` environment variable to point at a developer's
  tunnelled Harness deployment. Release builds ignore it.

### IPC

- New commands `connect_harness(attempt_id)` and
  `cancel_harness_sign_in(attempt_id)`, returning a `HarnessSignInResult`.
  These are added to `frontend/ipc.ts` and to the `main.rs` registration.
- `ProviderConnection` and `PlanSyncReport` keep their shape; Harness is one
  more catalog row.
- The frontend adds `frontend/components/provider-auth/HarnessSignIn.tsx` and
  binds it in `frontend/screens/Connections.tsx`. `NextUpSection.tsx` already
  refreshes every plan connection.

No schema migration is needed: `scheduled_workouts` already stores the
external revision, the local time and the time zone.

## Test strategy

- **`crates/tp-integrations/tests/harness.rs`** runs against a hermetic
  in-process stub. The stub serves the metadata, an `/authorize` that
  redirects straight to the loopback, a `/token` that verifies PKCE and
  rotates refresh tokens, and `/api/v1/scheduled-workouts` pages. Every
  response body comes from Harness's generated fixtures, vendored under
  `crates/tp-integrations/tests/fixtures/harness/` with the source Harness
  commit recorded. Tests cover the code exchange, refresh rotation, paging,
  the error mapping (401, 403, 503, malformed and oversized responses), and
  that no credentials are forwarded on redirects. They need no external
  process.
- **Harness side:** the real Logto, loopback and `/api/v1` path is proved by
  Harness's `pnpm dev:test:oauth` (see the dependency above). That test drives
  a Node client, not TrainerPro's binary.
- **Backend tests:** `harness_sync` reconciliation (insert, revision update,
  move, cancellation retiring the schedule, other sports skipped, invalid
  spec as an issue, failure preserving the cache), provider catalog and
  dispatch tests in `commands/providers.rs`, and the loopback attempt
  (`state` mismatch, cancel, second callback ignored).
- **Frontend:** `frontend/harnessSignIn.test.mjs`, mirroring the Garmin
  sign-in test.
- **Manual gate:** a new `backend/tests/e2e/scenarios/harness-planning.md`
  modelled on `garmin-planning.md`. It runs in packaged TrainerPro QA against
  production Harness, or against `./deploy/local` through
  `TRAINERPRO_HARNESS_ORIGIN`, with a test athlete: sign-in, Sync now, a revision and a
  move made through the Harness agent, a cancellation, an offline restart, a
  simulated ride, and disconnect. Windows sign-in is a separate gate.
- **Finish** with `cargo test --workspace`, `npm run build` and
  `cargo fmt --all -- --check`.

## Risks

- **Provider identity and account switching.** Rows are scoped to the
  connection. A different `sub` must not inherit the previous account's
  schedules.
- **Duplicates through Garmin.** Harness also delivers to Garmin, so the same
  session can appear twice. This is documented, not deduplicated, because
  PRODUCT.md says equal content is not identity.
- **Refresh-token rotation.** Logto rotates refresh tokens, and losing the new
  one forces a fresh sign-in. The token is persisted before the access token
  is used, and refreshes are serialized by the provider guard.
- **Loopback redirect.** The pinned Logto 1.45 image matches CIMD loopback
  redirects while ignoring the port; the path must match exactly. This comes
  from reading Logto's code. Nothing has exercised it yet, and the Harness
  OAuth test below is what proves it.
- **The grant inactivity clock.** Harness grants expire after 90 days without
  use. Riders who rarely sync will see Needs sign-in.
- **Personal data.** Workouts include coaching notes. They stay in local
  SQLite like the Garmin cache, and are never logged.

## Decisions required

Resolved:

- **Sync window.** 7 days back and 3 days ahead, as Harness-specific
  constants. The look-back only exists so that cancellations of missed
  workouts clear. Workouts more than 3 days out are not cached for offline
  use.

- **Testing.** TrainerPro tests use a hermetic stub built on fixtures that
  Harness generates. Harness proves the real OAuth path in its Docker OAuth
  test. Live checks use production or a `./deploy/local` tunnel. There is no
  dev-mode issuer in Harness.
- **No desktop API-token field.** OAuth is the only way the desktop signs in,
  including for local development.

- **CIMD hosting.** For now, the Harness gateway serves the document at
  `https://harness-cloud.prolabs.space/oauth/trainerpro-desktop.json`, through
  a small static route added in the Harness PR. This ties TrainerPro sign-in
  on every Harness install to that deployment's uptime; only sign-in and sync
  depend on it. Moving the document to a TrainerPro-owned origin is a
  [roadmap](../ROADMAP.md#later--adaptive-coaching) follow-up.
