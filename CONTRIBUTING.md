# Contributing to TrainerPro

TrainerPro is a small project with deliberate product and architecture
boundaries. Discuss substantial features before implementing them; focused bug
fixes and documentation corrections can go directly to a pull request.

## Development setup

Install stable Rust, Node 22+, and the platform build tools. Then run:

```bash
npm install
npm run voice:models
npm run tauri:qa
```

TrainerPro QA uses a separate bundle identifier and data directory. Prefer the
simulated trainer and HRM; they support the same contracts and fault injection
as the physical-device paths. Fetch the pinned voice models before the first
debug launch and after model-manifest changes; debug startup does not fetch them.

For automated application checks, follow the [QA runner guide](backend/tests/e2e/README.md).

## Before submitting

Prefer tests of observable behavior at crate and IPC boundaries over tests of
private structs. Rust crate tests belong in the crate's `tests/` directory when
they can use its public API. Keep narrow inline tests for private protocol or
coordination invariants that have no practical public test path; do not expose
production internals solely to move a test.

Maintain automated coverage for parsing, compilation, engine effects, metrics,
FIT output, database reconciliation, source adapters, simulator faults, and a
complete simulated ride. Changes to device lifecycle, packaging, or FIT output
also require the applicable manual checks in [the roadmap](docs/ROADMAP.md).

Run focused tests while developing, including `npm run test:frontend` for
frontend behavior. For changes spanning Rust and TypeScript, finish with:

```bash
cargo test --workspace
npm run build
```

Pull requests and pushes to `main` run these checks in
[CI](.github/workflows/ci.yml) on macOS. The backend scenarios in
`backend/tests/scenario_*.rs` drive the real commands through each provider
state, with loopback stubs serving `testdata/providers/` in place of Garmin and
Harness. With `--features simulator` (CI's coverage step), further scenarios
ride short workouts on the simulated trainer and heart-rate monitor and manage
simulated devices.

CI also reports line coverage in the job summary. `npm run coverage` produces
the same report locally (first run `rustup component add llvm-tools-preview`
and `cargo install cargo-llvm-cov`). Rust coverage
must stay at or above the floor in `tools/coverage/rust.mjs`, which excludes
the hardware-only BLE drivers; raise the floor in the pull request that earns
it. Frontend coverage is reported without a floor.

Run `cargo fmt --all -- --check` before and after Rust edits. If the baseline
fails in unrelated files, fix only formatting introduced by your change. Before
committing, inspect `git diff --check`, the changed-file list, and `git status`.

Never commit `dist/`, `target/`, credentials, personal activity data, or built
application bundles.

## Architecture guardrails

- Keep `tp-core` pure: no I/O, async, BLE, or Tauri dependencies.
- Keep hardware behind `TrainerConnection`, `HeartRateConnection`, and
  `StandaloneControllerConnection`; simulators must exercise the same behavior.
- Extend the component that already owns a responsibility. Do not create
  parallel state channels or generic abstractions without multiple consumers,
  a real invariant, or a clear ownership boundary.
- Treat serialized Rust values and `frontend/ipc.ts` as one API.
- WorkoutSpec is the canonical workout definition. ZWO, ERG, MRC, and provider formats
  are boundary adapters, not internal identity.

See [the architecture guide](docs/architecture.md) for ownership and flows,
[the behavior spec](docs/SPEC.md) for current requirements, and
[the WorkoutSpec specification](docs/workout-spec.md) for the workout format.

## Adding a workout source

The existing library-source extension point consists of a backend adapter that
produces a `WorkoutSpec` and a frontend descriptor in
`frontend/sources.ts`. Configuration uses the existing source values bag.

Provider schedule sync is a different lifecycle. Add a concrete integration
with explicit identity, ownership, retry, and reconciliation semantics; do not
turn the library-source registry into a generic connector framework.

## Documentation

Documentation is part of the product contract. Apply these rules whenever a
change affects it:

1. **State purpose and audience.** Every file under `docs/` begins with a
   one-line purpose and audience.
2. **Choose one category.** A document is product/feature-oriented (intent,
   behavior, scope, external contract) or technical/architecture-oriented
   (boundaries, flows, invariants, normative formats).
3. **Give each fact one home.** Link to the canonical explanation instead of
   copying it. `PRODUCT.md` owns the durable destination, `SPEC.md` current
   application behavior, `integrations.md` connected-provider behavior, and
   `ROADMAP.md` unfinished sequencing.
4. **Prefer current truth.** Delete completed plans and superseded research;
   Git history is the archive.
5. **Let code own implementation detail.** Internal types, SQL, IPC payloads,
   protocol bytes, constants, and test matrices belong in code and tests unless
   they form a public or normative contract.
6. **Keep rationale proportional.** Preserve it only when it prevents a likely
   future mistake. Do not retain catalogs of rejected alternatives.
7. **Stay concise.** About 1,000 words is the default budget. A normative
   reference may be longer when every extra section is part of its contract.

A new feature document needs durable external knowledge or a distinct audience
that cannot be served by an existing document. Name it `docs/feature-<name>.md`.

## Releases

A `v*` tag triggers `.github/workflows/release.yml`, which builds unsigned
macOS and Windows packages and attaches them to a draft GitHub release. Signing
and notarization credentials remain maintainer responsibilities.

### Signed macOS release (local)

Requires a **Developer ID Application** certificate in the login keychain
(`security find-identity -v -p codesigning`) and, once per machine, stored
notarization credentials using an app-specific password from
[account.apple.com](https://account.apple.com):

```sh
xcrun notarytool store-credentials trainerpro-notary \
  --apple-id <apple-id> --team-id <team-id>
```

1. Set the same version in `package.json` and `backend/tauri.conf.json`, merge
   to `main`, and build from a clean `main` checkout.
2. Build a signed universal bundle. Signing enables the hardened runtime;
   `backend/Entitlements.plist` grants the microphone entitlement it requires.

   ```sh
   APPLE_SIGNING_IDENTITY="Developer ID Application: <name> (<team-id>)" \
     npm run tauri build -- --target universal-apple-darwin --bundles app,dmg
   ```

3. Notarize and staple the DMG, then confirm Gatekeeper accepts it:

   ```sh
   DMG=target/universal-apple-darwin/release/bundle/dmg/TrainerPro_<version>_universal.dmg
   xcrun notarytool submit "$DMG" --keychain-profile trainerpro-notary --wait
   xcrun stapler staple "$DMG"
   spctl -a -t open --context context:primary-signature -vv "$DMG"
   ```

4. Push a `v<version>` tag on `main`. When the release workflow finishes,
   replace its unsigned macOS DMG on the draft release with the stapled one
   (`gh release upload v<version> "$DMG" --clobber`), then publish the draft.

Packaged Tauri builds, including QA and release CI, fetch the pinned voice models
through the shared pre-build hook before compiling the frontend. Downloads need
network access on a clean checkout; verified local assets are reused offline.
Size or SHA-256 verification failure stops the build before bundling.
