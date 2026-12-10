# Harness as a Next Up plan source: remaining work

**Purpose:** Track what is still needed after the TrainerPro side of the Harness plan source shipped.
**Audience:** Maintainers of TrainerPro and Harness.
**Status:** Approved

TrainerPro now signs in to Harness and syncs its scheduled cycling workouts into
Next Up. [Integrations](../integrations.md#harness) describes the current behavior.
Riders can't use it until the Harness changes below are deployed.

## Harness PR (dependency)

- Serve the TrainerPro desktop CIMD document at
  `https://harness-cloud.prolabs.space/oauth/trainerpro-desktop.json`, through a
  small static gateway route. The document describes a public client with
  `token_endpoint_auth_method: none` and the redirect `http://127.0.0.1/callback`
  (Logto ignores the loopback port). It allows the `authorization_code` and
  `refresh_token` grants and the `code` response type. Add the document's URL to
  `HARNESS_OAUTH_CLIENTS` in `deploy/compose.oauth.yaml`.
- Make `harness-admin seed-demo` save 3–4 scheduled workouts through the normal
  plan-save path. Date them from the setup day, and make reruns idempotent.
- Generate contract fixtures from the real router, and add a drift check to
  `pnpm dev:check`. The set covers discovery metadata, a multi-page
  `view=current` walk and an empty page, cycling, running and strength
  workouts, a revision bump, and error bodies with `www-authenticate`.
- Add a cargo test of `/v1/scheduled-workouts` with a delegated JWT, using the
  mock Logto provider.
- Extend `pnpm dev:test:oauth` with a loopback CIMD client shaped like
  TrainerPro's. It covers PKCE on a random port, `/api/v1` paging, refresh, a
  401 for an unlisted client, and the cutoff after disconnect.

## TrainerPro follow-ups

- Replace the hand-written fixtures in `testdata/providers/harness/` with the
  Harness-generated set, pinned to a Harness commit.
- Run the [Harness planning](../../backend/tests/e2e/scenarios/harness-planning.md)
  scenario in packaged TrainerPro QA once the Harness PR is deployed. Windows
  sign-in is a separate gate.
- Moving the CIMD document to a TrainerPro-owned origin is tracked in the
  [roadmap](../ROADMAP.md#later--adaptive-coaching).
