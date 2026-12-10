---
name: build-code
description: Implement an approved plan from docs/roadmap-plans/ through verification, independent review and a ready pull request, stopping before merge. Use when the user asks to build, implement or ship a plan or spec.
argument-hint: "[plan name or path in docs/roadmap-plans/]"
---

# Build code from an approved plan

Take one approved plan to a complete, reviewable pull request. Invoking this
skill is the user's go-ahead to branch, commit, push and open the PR. It is
never a go-ahead to merge.

The plan: $ARGUMENTS

## 1. Check the plan is ready

Read the plan in `docs/roadmap-plans/`. If no plan is named, list the ones
there and ask which one.

Implementation starts only when the plan's status is `Approved`, its
"Decisions required" section is empty or gone, and it covers ownership, the
interfaces that change, technical decisions and test strategy. If any of that
is missing, stop and tell the user exactly what is open; `build-spec` is the
way to close it. Implementing around an open decision produces a PR the user
has to unpick.

If the plan is larger than one reviewable PR, agree with the user which slice
this run delivers before starting.

## 2. Prepare the branch

Run `git status`. Unrelated uncommitted work belongs to the user: leave it
alone and ask how to proceed if it would end up in the diff. Fetch, then create
a branch from the current `origin/main` named for the change. Do not build on
an existing PR branch; `AGENTS.md` keeps unrelated work out of one.

Run `cargo fmt --all -- --check` before the first Rust edit and note any
baseline failures, so later you can tell your formatting from what was already
there.

## 3. Implement

Read the documents `AGENTS.md` assigns to the area before changing it, and keep
to its constraints and conventions. Work through the acceptance criteria,
writing the tests the plan's test strategy calls for alongside the code, and
run focused tests as you go: `cargo test -p <crate> <filter>` for Rust,
`npm run test:frontend` for frontend behavior.

Stay inside the plan. Routine implementation details are yours to settle. A
material deviation in scope, ownership, IPC or file-format contracts, or device
policy is not: stop, explain what you found and what you recommend, and
continue once the user answers.

## 4. Verify

Run the checks that match what you changed:

| Changed                              | Run                                                           |
| ------------------------------------ | ------------------------------------------------------------- |
| Rust                                 | `cargo fmt --all -- --check`, then `cargo test --workspace`   |
| Frontend                             | `npm run test:frontend`, then `npm run build`                 |
| Rust payloads or `frontend/ipc.ts`   | both rows above                                               |
| Voice commands or matching           | `npm run voice:conformance`                                   |
| UI behavior                          | the matching scenario in `backend/tests/e2e/scenarios/`       |
| Packaging, or a UI feature completed | the scenario against `npm run tauri:qa:build -- --bundles app` |

Fix failures and rerun until the checks pass. Fix formatting your change
introduced; report unrelated baseline failures without changing them. Keep the
commands and their results; the reviewer and the PR description both need
them. If a check cannot run here, record that it did not run instead of
treating it as passed.

UI scenarios run against the TrainerPro QA identity only, following
`backend/tests/e2e/README.md`. For a packaged run, resolve `TrainerPro QA.app`
by its exact absolute path and confirm `CFBundleIdentifier` is
`com.trainerpro.desktop.qa` before touching it. Never launch, quit or interact
with the regular TrainerPro identity.

Some gates cannot be closed from here: physical BLE disconnect and reconnect,
real provider uploads, Windows. Simulator and automated success does not
establish them. List each one the change touches as still open, for the PR
description and for `docs/ROADMAP.md` if it is not already there.

## 5. Independent review

Commit the work locally first, after inspecting the changed-file list,
`git status` and `git diff --check`, so the reviewer sees a fixed diff.

Start a fresh general-purpose subagent, not a fork, so the review is not
anchored on your own reasoning. Give it:

- the full text of [review-prompt.md](review-prompt.md),
- the plan path,
- the diff range (`origin/main...HEAD`),
- the verification commands you ran and their results, and the manual gates
  still open,
- on later rounds, the previous findings and what you changed in response.

Leave out your own opinion of the change.

Act on the result:

- Fix every P0 and P1 finding and every unmet acceptance criterion. If you
  believe a finding is wrong, check it against the code; when it does not hold,
  say why in the next round's notes instead of changing code to satisfy it.
- Take P2 and P3 findings that are cheap and in scope. List the rest in the PR.
- After fixing, rerun the affected checks from step 4, commit, and review
  again.

Three review rounds is the limit. If blocking findings remain after the third,
stop and give the user the findings and your read of why they are not
converging.

## 6. Reconcile documentation

Update the canonical documents the change affects: `docs/SPEC.md` for behavior
that now exists, `docs/architecture.md` for ownership and flows,
`docs/integrations.md` for provider behavior, and `docs/ROADMAP.md` for items
finished or manual checks added. When the plan is fully delivered, move
anything still true into those documents, remove the plan file and fix links
to it; `CONTRIBUTING.md` deletes completed plans. When only part is delivered,
cut the finished parts from the plan and leave the remaining work.

## 7. Open the pull request

Inspect the changed-file list, `git status` and `git diff --check` once more.
`dist/`, `target/`, credentials, personal activity data and built application
bundles stay out. Commit with concise imperative messages, push the branch and
open the PR against `main`.

The description states:

- the problem and the resulting behavior;
- each acceptance criterion and the evidence that it is met;
- verification, with automated checks, QA application runs and manual hardware
  or provider checks reported separately, and claims limited to the paths
  actually exercised;
- manual gates still open;
- deviations from the plan, outstanding risks, review findings left open, and
  the areas most worth a human look.

Then stop and give the user the PR link, what was verified and what was not,
and anything they need to decide. Merging waits for their explicit approval.
