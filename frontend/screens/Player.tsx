import { useCallback, useEffect, useRef, useState } from "react";
import { AppError, CadenceNag, PlayerWorkoutProfile, fmtDuration, ipc } from "../ipc";
import { useStore } from "../state";
import WorkoutGraph from "../components/WorkoutGraph";
import { BoltIcon, CadenceIcon, HeartIcon, MiniIcon } from "../components/MetricIcons";
import {
  COUNTDOWN_LEAD_S,
  isMuted,
  playCountdown,
  playEnd,
  playPacer,
  primePacer,
  primeSounds,
  setMuted,
  stopPacer,
} from "../sounds";
import { createCadencePacer, prefersReducedMotion } from "../cadenceNag";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ControllerInputEvent } from "../ipc";
import { createControllerInputHandler } from "../controllerInput";
import { playerActions } from "./Player.actions";
import { useIntervalClock } from "../intervalClock";

const STATS_KEY = "trainerpro.player.stats";
/** Position moves of more than this between two states are a skip or a
    Go To, not the clock ticking. State arrives about once a second. */
const POSITION_JUMP_S = 3;
/** The rpm reading's nag shake; the HUD shakes its whole window instead. */
const NAG_SHAKE_KEYFRAMES = [0, -14, 14, -11, 11, -7, 7, 0].map((offsetPx) => ({
  transform: `translateX(${offsetPx}px)`,
}));
const NAG_SHAKE_DURATION_MS = 480;

function settlePlayerAction(action: Promise<void>): void {
  void action.catch(() => undefined);
}

/** One cell of the stats strip. A metric with no data yet reads as a dash. */
function Stat({
  value,
  unit,
  label,
  digits = 0,
}: {
  value: number | null;
  unit?: string;
  label: string;
  digits?: number;
}) {
  return (
    <div className="stat">
      <span className="stat-value">
        {value === null ? "–" : value.toFixed(digits)}
        {value !== null && unit && <span className="stat-unit">{unit}</span>}
      </span>
      <span className="stat-label">{label}</span>
    </div>
  );
}

export default function Player({ workout }: { workout: PlayerWorkoutProfile | null }) {
  const {
    player,
    measurement,
    rideTrace,
    settings,
    go,
    pushToast,
    clearRideTimeline,
  } = useStore();
  /** Both clocks show elapsed by default; clicking one toggles it to remaining.
      The interval clock's direction is shared with the mini HUD. */
  const [showRemaining, setShowRemaining] = useState(false);
  const [showIntervalElapsed, toggleIntervalClock] = useIntervalClock();
  const [muted, setMutedState] = useState(isMuted);
  /** The large stats strip is opt-in and the choice sticks across rides;
      collapsed, the same figures stay on one line. */
  const [showStats, setShowStats] = useState(
    () => localStorage.getItem(STATS_KEY) === "1",
  );
  const toggleStats = useCallback(() => {
    setShowStats((v) => {
      localStorage.setItem(STATS_KEY, v ? "0" : "1");
      return !v;
    });
  }, []);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (!player) return;
      if (e.key === "s") {
        settlePlayerAction(playerActions.skipSegment());
      } else if (e.key === "e") {
        settlePlayerAction(playerActions.setErg(!player.erg_enabled));
      } else if (e.key === "d") {
        toggleStats();
      } else if (e.key === "m") {
        if (player.phase !== "ready") void ipc.openMiniHud().catch(() => undefined);
      } else if (e.key === "ArrowUp") {
        settlePlayerAction(playerActions.setIntensity(player.intensity + 0.01));
      } else if (e.key === "ArrowDown") {
        settlePlayerAction(playerActions.setIntensity(player.intensity - 0.01));
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [player, toggleStats]);

  // Minimizing while riding means "out of my way, keep riding": switch to
  // the mini HUD. Paused, ready, or finished, minimize just minimizes. A
  // minimized webview reports itself hidden; the window check keeps a
  // merely covered window from triggering it.
  const ridePhase = player?.phase ?? null;
  useEffect(() => {
    if (ridePhase !== "riding") return;
    const onVisibility = () => {
      if (document.visibilityState !== "hidden") return;
      void getCurrentWindow()
        .isMinimized()
        .then((minimized) => {
          if (minimized) return ipc.openMiniHud();
        })
        .catch(() => undefined);
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, [ridePhase]);

  useEffect(() => {
    let disposed = false;
    const input = createControllerInputHandler({
      visible: () => document.visibilityState === "visible",
      pauseResume: () => {
        const current = useStore.getState().player;
        if (current?.phase === "riding") settlePlayerAction(playerActions.pauseRide());
        else if (current?.phase === "paused") settlePlayerAction(playerActions.resumeRide());
      },
    });
    const subscription = listen<ControllerInputEvent>("controller_input", ({ payload }) => {
      if (!disposed) input(payload);
    });
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten());
    };
  }, []);

  // Countdown into each segment boundary. State arrives about once a second,
  // so arm a timer as soon as the boundary is within a tick of the lead-in and
  // let it land on the beat; seg_idx keeps it to one cue per segment.
  const cueTimer = useRef<number | null>(null);
  const cuedSeg = useRef<number | null>(null);
  const lastElapsedS = useRef<number | null>(null);
  const chimed = useRef(false);
  useEffect(() => {
    return () => {
      if (cueTimer.current !== null) window.clearTimeout(cueTimer.current);
    };
  }, []);
  useEffect(() => {
    if (!player) return;
    const { phase, seg_idx, seg_remaining_s, elapsed_s, workout_duration_s } = player;
    // A jump (either direction) invalidates a cue armed for the old position
    // and lets the same interval be cued again when it is restarted.
    const previous = lastElapsedS.current;
    lastElapsedS.current = elapsed_s;
    if (
      previous !== null &&
      (elapsed_s < previous || elapsed_s - previous > POSITION_JUMP_S)
    ) {
      if (cueTimer.current !== null) {
        window.clearTimeout(cueTimer.current);
        cueTimer.current = null;
      }
      cuedSeg.current = null;
    }
    if (phase !== "riding") {
      // Pausing drops the pending cue; resuming re-arms it from the new state.
      if (cueTimer.current !== null) {
        window.clearTimeout(cueTimer.current);
        cueTimer.current = null;
      }
      cuedSeg.current = null;
      if (phase === "finished" && !chimed.current) {
        chimed.current = true;
        playEnd();
      }
      return;
    }
    chimed.current = false;
    if (seg_idx === null || seg_idx === cuedSeg.current) return;
    const lead_ms = (seg_remaining_s - COUNTDOWN_LEAD_S) * 1000;
    if (lead_ms > 1000) return; // boundary still more than a tick away
    cuedSeg.current = seg_idx; // mark handled so we don't re-check every tick
    // The final segment's boundary is the workout END — that gets end.wav (the
    // `finished` branch above), never a next-interval countdown. Don't arm it.
    if (elapsed_s + seg_remaining_s >= workout_duration_s - 0.5) return;
    cueTimer.current = window.setTimeout(() => {
      cueTimer.current = null;
      playCountdown();
    }, Math.max(0, lead_ms));
  }, [player]);

  // Cadence nags. This window stays mounted behind the mini HUD, so it plays
  // the pacer for both.
  const cadenceReading = useRef<HTMLSpanElement | null>(null);
  const [cadencePacer] = useState(() => createCadencePacer({ play: playPacer, stop: stopPacer }));
  const naggerEnabled = settings?.cadence_nag.enabled ?? false;
  useEffect(() => {
    cadencePacer.observe(player, naggerEnabled);
  }, [cadencePacer, player, naggerEnabled]);
  useEffect(() => {
    let disposed = false;
    const subscription = listen<CadenceNag>("cadence_nag", ({ payload }) => {
      if (disposed) return;
      cadencePacer.nag(payload);
      // A hidden window would save the animation up and play it on return.
      const visible = document.visibilityState === "visible";
      if (visible && payload.shake_enabled && !prefersReducedMotion()) {
        cadenceReading.current?.animate(NAG_SHAKE_KEYFRAMES, {
          duration: NAG_SHAKE_DURATION_MS,
          easing: "ease-in-out",
        });
      }
    });
    return () => {
      disposed = true;
      stopPacer();
      void subscription.then((unlisten) => unlisten());
    };
  }, [cadencePacer]);

  if (!player) {
    return (
      <div className="screen">
        <p className="empty">No workout loaded.</p>
        <button onClick={() => go("library")}>Back to Workouts</button>
      </div>
    );
  }

  const segments = workout?.segments ?? [];
  const power = measurement?.power_smoothed_3s_w ?? measurement?.power_w ?? null;
  const targetPower = player.target_power_w;
  const weight = settings?.profile.weight_kg ?? null;
  const wkg =
    power !== null && weight !== null && weight > 0 ? (power / weight).toFixed(1) : null;
  const powerClass =
    power !== null && targetPower !== null && targetPower > 0
      ? Math.abs(power - targetPower) / targetPower <= 0.05
        ? "on-target"
        : "off-target"
      : "";
  const remaining_s = Math.max(0, player.workout_duration_s - player.elapsed_s);
  // Interval elapsed needs the segment's length, which only the detail rows
  // carry; without them the interval clock stays on remaining.
  const segment = player.seg_idx !== null ? (segments[player.seg_idx] ?? null) : null;
  const segElapsed_s = segment
    ? Math.max(0, segment.duration_s - player.seg_remaining_s)
    : null;
  const showSegRemaining = !showIntervalElapsed || segElapsed_s === null;
  // Live EF, the same shape as the W/kg beside it: what the ratio is right now,
  // off the displayed (3 s smoothed) watts. The session figure — NP over average
  // HR — is the one in the stats strip.
  const hr = measurement?.heart_rate_bpm ?? null;
  const liveEf = power !== null && hr !== null && hr > 0 ? (power / hr).toFixed(2) : null;
  const targetCadence = player.target_cadence_rpm;
  const targetLabel = !player.erg_enabled
    ? "ERG off"
    : player.phase === "ready"
      ? "ready to start"
      : targetPower !== null
        ? `target ${targetPower} W`
        : // An open interval shows the author's text for it when there is
          // one; the generic line only when there is nothing better.
          `open · ${segment?.note ?? "ride as you like"}`;

  // One list feeds both the collapsed line and the expanded strip. Session
  // EF is named apart from the live EF under the heart rate: same units,
  // different question, NP over average HR for the ride so far.
  const rideStats: {
    value: number | null;
    unit?: string;
    label: string;
    peekLabel: string;
    digits: number;
  }[] = [
    { value: player.average_power_w, unit: "W", label: "avg power", peekLabel: "W avg", digits: 0 },
    { value: player.normalized_power_w, unit: "W", label: "NP", peekLabel: "W NP", digits: 0 },
    { value: player.training_stress_score, label: "TSS", peekLabel: "TSS", digits: 0 },
    { value: player.ef, label: "session EF", peekLabel: "EF", digits: 2 },
    { value: player.kcal, unit: "kcal", label: "calories", peekLabel: "kcal", digits: 0 },
  ];

  async function endRide() {
    if (
      player!.phase !== "finished" &&
      !confirm("End the ride now? The completed portion will be saved.")
    )
      return;
    try {
      const summary = await ipc.endRide();
      useStore.setState({ summary, screen: "summary", player: null, measurement: null });
      clearRideTimeline();
      void useStore.getState().refreshActivities();
      // Ended from here, so the HUD has nothing left to show.
      void ipc.closeMiniHud().catch(() => undefined);
    } catch (e) {
      pushToast("error", (e as AppError).message ?? String(e));
    }
  }

  function toggleErg() {
    settlePlayerAction(playerActions.setErg(!player!.erg_enabled));
  }

  /** Call inside a click: webviews unlock audio only there (see sounds.ts). */
  function primeRideSounds() {
    primeSounds();
    if (naggerEnabled) primePacer();
  }

  function toggleNagger() {
    if (!naggerEnabled) primePacer();
    settlePlayerAction(playerActions.setCadenceNagEnabled(!naggerEnabled));
  }

  function goToSegment(index: number) {
    settlePlayerAction(playerActions.goToSegment(index));
  }

  return (
    <div className="player">
      <h1 className="player-title">{player.workout_name}</h1>

      <div className="player-graph">
        {workout && (
          <WorkoutGraph
            graph={workout.graph}
            durationS={player.workout_duration_s}
            progressS={player.elapsed_s}
            height={140}
            segments={segments}
            ftp={workout.ftp_w}
            activeIndex={player.seg_idx}
            trace={rideTrace}
            onGoTo={player.phase !== "finished" ? goToSegment : undefined}
          />
        )}
      </div>

      <div className="player-metrics">
        <div className={`metric ${powerClass}`}>
          <span className="metric-value">{power ?? "–"}</span>
          <span className={`metric-target ${player.erg_enabled ? "" : "erg-off"}`}>
            {targetLabel}
            {player.intensity !== 1.0 && (
              <span className="intensity-badge">
                {" "}· {Math.round(player.intensity * 100)}% intensity
              </span>
            )}
            {wkg !== null && <span className="metric-wkg"> · {wkg} W/kg</span>}
          </span>
          <span className="metric-label">
            <BoltIcon /> watts
          </span>
        </div>
        <div className="metric">
          <span className="metric-value" ref={cadenceReading}>
            {measurement?.cadence_rpm ?? "–"}
          </span>
          <span className="metric-sub">
            {targetCadence !== null ? `target ${targetCadence} rpm` : ""}
          </span>
          <span className="metric-label">
            <CadenceIcon /> rpm
          </span>
        </div>
        <div className="metric">
          <span className="metric-value">{hr ?? "–"}</span>
          {/* Efficiency factor rides under the heart rate for the same reason
              W/kg rides under the watts: it is that number, per body. */}
          <span className="metric-sub">{liveEf !== null ? `${liveEf} EF` : ""}</span>
          <span className="metric-label">
            <HeartIcon /> bpm
          </span>
        </div>
      </div>

      <div className="player-clocks">
        <button
          className="clock clock-toggle"
          title="Click to switch between elapsed and remaining"
          onClick={() => setShowRemaining((v) => !v)}
        >
          <div className="countdown">
            {fmtDuration(showRemaining ? remaining_s : player.ride_s)}
          </div>
          <div className="clock-label">
            {showRemaining ? "total remaining" : "total elapsed"}
          </div>
        </button>

        <button
          className="clock clock-toggle"
          title="Click to switch between elapsed and remaining"
          onClick={toggleIntervalClock}
          disabled={segElapsed_s === null}
        >
          <div className="countdown">
            {fmtDuration(showSegRemaining ? player.seg_remaining_s : segElapsed_s!)}
          </div>
          <div className="clock-label">
            {showSegRemaining ? "interval remaining" : "interval elapsed"}
          </div>
        </button>
      </div>

      <div className="stats-panel">
        <button
          className="stats-disclosure"
          type="button"
          aria-expanded={showStats}
          onClick={toggleStats}
          title="Average power, NP, TSS, EF and calories for the ride so far (d)"
        >
          <svg className="stats-chevron" viewBox="0 0 10 10" aria-hidden="true">
            <path d="M3 1l5 4-5 4z" />
          </svg>
          {showStats ? (
            <span>Ride stats</span>
          ) : (
            <span className="stats-peek">
              {rideStats.map((stat) => (
                <span key={stat.label} className="stats-peek-item">
                  {stat.value === null ? "–" : stat.value.toFixed(stat.digits)}
                  <span className="stats-peek-label"> {stat.peekLabel}</span>
                </span>
              ))}
            </span>
          )}
        </button>
        {showStats && (
          <div className="stats-strip">
            {rideStats.map((stat) => (
              <Stat
                key={stat.label}
                value={stat.value}
                unit={stat.unit}
                label={stat.label}
                digits={stat.digits}
              />
            ))}
          </div>
        )}
      </div>

      <div className="player-controls">
        {player.phase === "ready" && (
          <button
            className="go big"
            onClick={() => {
              primeRideSounds();
              settlePlayerAction(playerActions.startRide());
            }}
          >
            ▶ Start
          </button>
        )}
        {player.phase === "riding" && (
          <button className="big" onClick={() => settlePlayerAction(playerActions.pauseRide())}>
            ❚❚ Pause
          </button>
        )}
        {player.phase === "paused" && (
          <button
            className="go big"
            onClick={() => {
              primeRideSounds();
              settlePlayerAction(playerActions.resumeRide());
            }}
          >
            ▶ Resume
          </button>
        )}
        <button
          onClick={() => settlePlayerAction(playerActions.skipSegment())}
          disabled={player.phase === "ready"}
        >
          Skip ⏭
        </button>
        <button
          onClick={() => settlePlayerAction(playerActions.setIntensity(player.intensity - 0.01))}
        >
          −1%
        </button>
        <button
          onClick={() => settlePlayerAction(playerActions.setIntensity(player.intensity + 0.01))}
        >
          +1%
        </button>
        <button
          className={`sound-toggle ${muted ? "off" : "on"}`}
          onClick={() => {
            setMuted(!muted);
            setMutedState(!muted);
          }}
          title="Interval countdown, end-of-workout and cadence pacer sounds"
        >
          {muted ? "🔇" : "🔊"}
        </button>
        <button
          className={`nag-toggle ${naggerEnabled ? "on" : "off"}`}
          onClick={toggleNagger}
          disabled={settings === null}
          aria-pressed={naggerEnabled}
          title="Nag when cadence drifts off its target; set the limits in Settings, Cadence"
        >
          <span className="toggle-dot" aria-hidden="true" />
          Nag{naggerEnabled ? "" : " off"}
        </button>
        <button
          className={`erg-toggle ${player.erg_enabled ? "on" : "off"}`}
          onClick={toggleErg}
          title="ERG mode holds the target watts; off leaves the trainer in free resistance"
        >
          <span className="toggle-dot" aria-hidden="true" />
          ERG{player.erg_enabled ? "" : " off"}
        </button>
        <button
          className="mini-toggle"
          onClick={() => void ipc.openMiniHud().catch(() => undefined)}
          disabled={player.phase === "ready"}
          title="Shrink to a small always-on-top HUD (m)"
        >
          <MiniIcon /> Mini
        </button>
        <button className="danger" onClick={endRide}>
          End ride
        </button>
      </div>
      <p className="muted footnote">
        s skip · e ERG · d stats · m mini · ↑/↓ intensity ·
        right-click an interval to go to it
      </p>
    </div>
  );
}
