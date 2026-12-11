# Harness scheduled cycling

**Purpose:** Verify Harness sign-in, schedule reads, cached execution and failure behavior.
**Audience:** QA operators with a Harness test athlete whose coach can schedule workouts.

ID: `harness-planning`
Input: a Harness deployment that lists the TrainerPro desktop CIMD client
(production, or a `./deploy/local` tunnel selected with `TRAINERPRO_HARNESS_ORIGIN`
in a QA build); a test athlete with at least one cycling workout with a local
time, one all-day cycling workout and one running or strength session within
today through three days ahead; simulated trainer and HRM. Use the
[QA runner guide](../README.md). The operator changes the schedule through the
Harness agent; TrainerPro only reads it. Never put tokens, codes or identifying
response bodies in test artifacts.

1. In Settings → Connections, verify Harness offers **Sign in to Harness** and
   plan synchronization only. Start sign-in, choose **Cancel sign-in**, and verify
   the attempt ends. Start again, approve consent in the browser, and verify the
   browser shows the return-to-TrainerPro page, the card shows connected with
   the account, and the first sync reports added workouts.
2. Open Workouts. Verify the cycling workouts appear in Next Up with the right
   date, the local time for the timed one, the title, duration and targets. The
   running or strength session is absent and no sync issue is reported. Refresh
   twice: nothing duplicates or appears in the Library, and the second sync
   reports the workouts as up to date. No workout dated before today appears.
   With Garmin also connected and receiving Harness deliveries, each session
   appears once, as a `harness` card.
3. Have the operator move one workout and revise another through the Harness agent.
   Refresh and verify the moved date and revised content without duplicates.
   Cancel one and verify it leaves Next Up after refresh.
4. Load a Harness workout, have the operator revise it, refresh, and verify the
   loaded player's snapshot is unchanged.
5. Block network access to Harness and refresh. Verify a Harness sync error
   appears in Connections, the app keeps working, Garmin (if connected) still
   syncs, and cached Harness workouts remain in Next Up. Restart QA while offline;
   verify a cached Harness workout opens and executes with the simulated trainer.
6. Disconnect TrainerPro on the Harness website and refresh. Verify the card shows
   **sign in required** and cached workouts remain until reconnect or disconnect.
7. Disconnect Harness in TrainerPro. Verify its workouts leave Next Up while
   Activities and local copies remain.

PASS requires every live assertion. Record untested steps explicitly; the
automated stub tests do not establish live Logto consent, loopback redirect
acceptance or Windows behavior.
