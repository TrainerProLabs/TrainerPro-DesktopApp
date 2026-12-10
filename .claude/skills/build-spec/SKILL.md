---
name: build-spec
description: Turn an idea into a reviewable implementation plan in docs/roadmap-plans/. Use when the user wants to spec, plan or scope a feature or change before any code is written, or when substantial work has no approved plan yet.
argument-hint: "[idea, issue number, or existing plan to revise]"
---

# Build a spec

Write or revise one implementation plan in `docs/roadmap-plans/` and stop
there. The plan is what `build-code` implements and what the user approves, so
it has to settle ownership, the interfaces that change, the technical decisions
and the test strategy before implementation starts. `CONTRIBUTING.md` asks for
substantial features to be discussed first; the plan is that discussion in a
form a reviewer can check a diff against.

The request: $ARGUMENTS

## 1. Establish intent

Find out what outcome matters, who needs it, and which constraints apply. Take
whatever the request, a linked issue, `docs/ROADMAP.md` and `docs/PRODUCT.md`
already answer, and ask the user only for what is left. Ask those questions
together, before drafting, so the draft is not built on a guess about scope.

## 2. Ground it in the repository

Read `AGENTS.md`, then the code and tests the change would touch, and the
documents that own the affected area: `docs/SPEC.md` for current behavior,
`docs/architecture.md` for ownership and flows, `docs/integrations.md` before
connected-provider behavior, `docs/workout-spec.md` before the workout format,
and any `docs/feature-*.md` that covers the feature. Check `docs/roadmap-plans/`
for a plan that already covers the work; revise it instead of adding a second
one.

The plan should describe what the repository does today, with the places it
would change named by path. Where a document and the code disagree, say so in
the plan and state which one the plan treats as correct.

Some proposals are decisions for the user and belong under "Decisions
required", not folded into the design:

- anything that would put I/O, async, BLE or Tauri into `tp-core`;
- hardware behavior outside `TrainerConnection`, `HeartRateConnection` or
  `StandaloneControllerConnection`;
- a new abstraction, crate, update channel or connection-state mirror where an
  existing owner could be extended;
- unifying trainer and HRM paths;
- a new `docs/feature-*.md` document.

## 3. Write the plan

Save it as `docs/roadmap-plans/<kebab-case-name>.md` in this shape:

```markdown
# <Title>

**Purpose:** <what this plan proposes, one sentence>
**Audience:** <who reviews or implements it>
**Status:** Proposed

## Outcome

Two or three sentences: what changes for the rider or maintainer, and why it
matters now.

## Acceptance criteria

- [ ] <observable result and how it is checked>

## Out of scope

- <behavior deliberately excluded>

## Design

Ownership, the interfaces that change (IPC payloads and `frontend/ipc.ts`,
device traits, WorkoutSpec, FIT output, database schema, provider calls), and
the decisions already made with a line of rationale each.

## Test strategy

Which automated tests cover the change, at which boundary, and which manual
checks remain.

## Risks

## Decisions required

- <open question, with a recommendation>
```

What makes each part useful:

- **Acceptance criteria** are what the reviewer in `build-code` checks the diff
  against, one by one. Each one states a result someone could observe and the
  check that shows it. Keep to eight or fewer; if the work needs more, propose
  splitting it into plans that can each ship as one PR, and say which depends
  on which.
- **Out of scope** is what stops the implementation from growing. Name the
  adjacent things a reader would reasonably expect and are not included.
- **Design** links to the canonical documents instead of restating them. When a
  serialized Rust payload changes, list every producer and consumer, since Rust
  and `frontend/ipc.ts` are one API. Give new fields and constants names that
  expose state, units and time windows.
- **Test strategy** prefers public behavior at crate and IPC boundaries, in a
  crate's `tests/` directory. Device work goes through the simulators, with
  fault tests that take the status receiver before injecting the fault. Say
  separately what still needs a manual gate, because simulator success does
  not establish it: physical BLE disconnect and reconnect, packaged
  TrainerPro QA runs, FIT output accepted by a real provider, Windows.
  Name the `backend/tests/e2e/scenarios/` file when one applies or needs
  adding.
- **Risks** names the danger zones that apply: device lifecycle and recovery,
  retained device objects mistaken for connectivity, FIT compatibility,
  database reconciliation, provider identity and account switching, packaging,
  personal activity data.
- **Decisions required** lists every question still open, each with your
  recommendation. Remove the section only when nothing is open.

Follow the documentation rules in `CONTRIBUTING.md`: about 1,000 words, one
home per fact, no session narrative or catalog of discarded approaches. If the
plan serves a `docs/ROADMAP.md` item, link the plan from that item.

## 4. Hand over

Check that the plan's links resolve. Leave it uncommitted unless the user asks
otherwise, and do not start implementing.

Finish by telling the user where the plan is, the decisions that need their
answer with your recommendation for each, and anything you could not verify.
The status stays `Proposed` until the user approves the plan; when they do, set
it to `Approved` and resolve the decisions section with their answers.
