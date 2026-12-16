// Mini HUD: the always-on-top strip rendered in its own window. Four cells
// (watts, rpm, bpm, interval clock) over a target line. A control bar pill
// appears below the strip on hover and pins while paused, reconnecting, or
// done; workout text cues show in a caption below that. It reads
// the same store the Player does — the backend emits every event to both
// windows — and sends the same player commands.

import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  ipc,
  type AppError,
  type CadenceNag,
  type ControllerInputEvent,
  type WorkoutSegmentRow,
} from "../ipc";
import { useStore } from "../state";
import { createControllerInputHandler } from "../controllerInput";
import { ExpandIcon } from "../components/MetricIcons";
import { HUD_DONE_HOLD_S, hudGridColumns, hudView, type HudCell } from "../miniHud";
import { useIntervalClock } from "../intervalClock";
import { playerActions } from "./Player.actions";
import { prefersReducedMotion } from "../cadenceNag";

/** How long an action error stays in the bar slot. */
const ERROR_DISPLAY_MS = 6_000;
/** Grace before the hover bar goes, so a pointer crossing the gap between
 * the strip and the pill does not collapse it. */
const CONTROL_BAR_HIDE_DELAY_MS = 250;
const MS_PER_S = 1_000;

interface Cue {
  message: string;
  until: number;
}

function settle(action: Promise<void>, onError: (message: string) => void): void {
  void action.catch((error: unknown) => {
    onError((error as AppError)?.message ?? String(error));
  });
}

function Cell({
  cell,
  last,
  onClick,
  title,
}: {
  cell: HudCell;
  last: boolean;
  onClick?: () => void;
  title?: string;
}) {
  return (
    <div
      className={`hud-cell ${last ? "hud-cell-last" : ""} ${cell.dimmed ? "hud-dimmed" : ""} ${onClick ? "hud-cell-clickable" : ""}`}
      onClick={onClick}
      title={title}
      data-tauri-drag-region
    >
      <span
        className={`hud-value ${cell.compact ? "hud-value-compact" : ""}`}
        style={{ color: cell.color }}
        data-tauri-drag-region
      >
        {cell.guidance === "up" && (
          <svg className="hud-guidance" viewBox="0 0 24 24" aria-label="more" role="img">
            <path d="M12 4l8 10H4z" />
          </svg>
        )}
        {cell.guidance === "down" && (
          <svg className="hud-guidance" viewBox="0 0 24 24" aria-label="less" role="img">
            <path d="M12 20L4 10h16z" />
          </svg>
        )}
        {cell.guidance === "hold" && <span className="hud-guidance-hold" aria-label="on target" role="img" />}
        {cell.value}
      </span>
      <span className="hud-label" style={{ color: cell.labelColor }} data-tauri-drag-region>
        {cell.fault && <span className="hud-fault-dot" aria-hidden="true" />}
        {cell.label}
      </span>
    </div>
  );
}

export default function MiniHud() {
  const { player, measurement, deviceStatus, summary, loadPlayer } = useStore();
  const [segments, setSegments] = useState<WorkoutSegmentRow[]>([]);
  const [ftpW, setFtpW] = useState<number | null>(null);
  const [cue, setCue] = useState<Cue | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showIntervalElapsed, toggleIntervalClock] = useIntervalClock();
  const [, setTick] = useState(0);
  const errorTimer = useRef<number | null>(null);
  const [pointerOverHud, setPointerOverHud] = useState(false);
  const controlBarHideTimer = useRef<number | null>(null);
  const [doneHoldRemainingS, setDoneHoldRemainingS] = useState<number | null>(null);

  // The window opens mid-ride, so hydrate what the events already delivered.
  useEffect(() => {
    void ipc.getPlayerState().then((state) => {
      if (state) loadPlayer(state);
    }).catch(() => undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const workoutSessionId = player?.workout_session_id;
  useEffect(() => {
    if (!workoutSessionId) return;
    let live = true;
    void ipc.getPlayerWorkoutProfile(workoutSessionId).then((profile) => {
      if (!live || !profile) return;
      setSegments(profile.segments);
      setFtpW(profile.ftp_w);
    }).catch(() => undefined);
    return () => {
      live = false;
    };
  }, [workoutSessionId]);

  // Workout text cues show in the caption for their display time.
  useEffect(() => {
    let disposed = false;
    let timer: number | null = null;
    const subscription = listen<{ message: string; duration_s: number }>("text_event", (e) => {
      if (disposed) return;
      const until = Date.now() + e.payload.duration_s * 1000;
      setCue({ message: e.payload.message, until });
      if (timer !== null) window.clearTimeout(timer);
      timer = window.setTimeout(() => setTick((n) => n + 1), e.payload.duration_s * 1000);
    });
    return () => {
      disposed = true;
      if (timer !== null) window.clearTimeout(timer);
      void subscription.then((unlisten) => unlisten());
    };
  }, []);

  // A cadence nag shakes this window. The main window, hidden behind it,
  // plays the pacer. Only the webview knows the reduced-motion preference.
  useEffect(() => {
    let disposed = false;
    const subscription = listen<CadenceNag>("cadence_nag", ({ payload }) => {
      if (disposed || !payload.shake_enabled || prefersReducedMotion()) return;
      void ipc.shakeMiniHud().catch(() => undefined);
    });
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten());
    };
  }, []);

  // The main window is hidden while the HUD is up, so its controller
  // handler ignores input; pause/resume lands here instead.
  useEffect(() => {
    let disposed = false;
    const input = createControllerInputHandler({
      visible: () => document.visibilityState === "visible",
      pauseResume: () => {
        const current = useStore.getState().player;
        if (current?.phase === "riding") act(playerActions.pauseRide());
        else if (current?.phase === "paused") act(playerActions.resumeRide());
      },
    });
    const subscription = listen<ControllerInputEvent>("controller_input", ({ payload }) => {
      if (!disposed) input(payload);
    });
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    return () => {
      if (errorTimer.current !== null) window.clearTimeout(errorTimer.current);
      if (controlBarHideTimer.current !== null) window.clearTimeout(controlBarHideTimer.current);
    };
  }, []);

  function keepControlBar() {
    if (controlBarHideTimer.current !== null) {
      window.clearTimeout(controlBarHideTimer.current);
      controlBarHideTimer.current = null;
    }
    setPointerOverHud(true);
  }

  function releaseControlBar() {
    if (controlBarHideTimer.current !== null) window.clearTimeout(controlBarHideTimer.current);
    controlBarHideTimer.current = window.setTimeout(() => {
      controlBarHideTimer.current = null;
      setPointerOverHud(false);
    }, CONTROL_BAR_HIDE_DELAY_MS);
  }

  // The ride is over: hold the totals for a beat, then hand over to the
  // full window. That also covers a ride that finished but could not be
  // saved, whose error toast only the main window shows.
  const rideOver = player?.phase === "finished" || (player === null && summary !== null);
  useEffect(() => {
    if (!rideOver) {
      setDoneHoldRemainingS(null);
      return;
    }
    let remainingS = HUD_DONE_HOLD_S;
    setDoneHoldRemainingS(remainingS);
    const timer = window.setInterval(() => {
      remainingS -= 1;
      if (remainingS > 0) {
        setDoneHoldRemainingS(remainingS);
        return;
      }
      window.clearInterval(timer);
      backToPlayer();
    }, MS_PER_S);
    return () => window.clearInterval(timer);
  }, [rideOver]);

  function showError(message: string) {
    setError(message);
    if (errorTimer.current !== null) window.clearTimeout(errorTimer.current);
    errorTimer.current = window.setTimeout(() => setError(null), ERROR_DISPLAY_MS);
  }

  function act(action: Promise<void>) {
    settle(action, showError);
  }

  function backToPlayer() {
    void ipc.closeMiniHud().catch(() => undefined);
  }

  function hideHud() {
    void ipc.hideMiniHud().catch(() => undefined);
  }

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape" || e.key === "m") backToPlayer();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const segment = player?.seg_idx != null ? (segments[player.seg_idx] ?? null) : null;
  const nextSegment = player?.seg_idx != null ? (segments[player.seg_idx + 1] ?? null) : null;
  const view = hudView({
    player,
    measurement,
    ftpW,
    segmentDurationS: segment?.duration_s ?? null,
    nextSegment,
    segmentRepeat: segment?.repeat ?? null,
    trainer: deviceStatus.trainer,
    hrm: deviceStatus.hrm,
    summary,
    cue: cue !== null && cue.until > Date.now() ? cue.message : null,
    error,
    showIntervalElapsed,
    doneHoldRemainingS,
  });
  const intervalCellIndex = view.cells.length - 1;

  // The window is exactly the strip until the control bar or a caption needs
  // room below it.
  const controlBarVisible = view.barPinned || pointerOverHud;
  const captionVisible = view.caption !== null;
  useEffect(() => {
    void ipc.setMiniHudLayout({ controlBarVisible, captionVisible }).catch(() => undefined);
  }, [controlBarVisible, captionVisible]);

  function cellClick(index: number): { onClick?: () => void; title?: string } {
    if (view.mode === "done" || index !== intervalCellIndex) return {};
    return { onClick: toggleIntervalClock, title: "Click to switch between remaining and elapsed" };
  }

  return (
    <div className="hud-window-stack" onMouseLeave={releaseControlBar}>
    <div
      className={`hud hud-${view.mode}`}
      style={{ borderColor: view.accent }}
      onDoubleClick={backToPlayer}
      onMouseEnter={keepControlBar}
      data-tauri-drag-region
    >
      <div
        className="hud-cells"
        style={{ gridTemplateColumns: hudGridColumns(view.cells) }}
        data-tauri-drag-region
      >
        {view.cells.map((cell, i) => (
          <Cell key={i} cell={cell} last={i === intervalCellIndex} {...cellClick(i)} />
        ))}
      </div>

      {view.strip !== null && (
        <div className="hud-strip" data-tauri-drag-region>
          <span data-tauri-drag-region>
            <span className="hud-strip-label" data-tauri-drag-region>Target </span>
            <span style={{ color: view.strip.targetColor }} data-tauri-drag-region>
              {view.strip.target}
            </span>
          </span>
          {view.strip.next !== null && (
            <span className="hud-strip-next" data-tauri-drag-region>{view.strip.next}</span>
          )}
          {view.strip.rep !== null && (
            <span className="hud-strip-rep" data-tauri-drag-region>
              <span className="hud-strip-label" data-tauri-drag-region>Rep </span>
              {view.strip.rep.number}
              <span className="hud-strip-rep-count" data-tauri-drag-region> / {view.strip.rep.count}</span>
            </span>
          )}
        </div>
      )}

      <div className="hud-progress" aria-hidden="true">
        <div
          className={`hud-progress-fill ${view.progress.dashed ? "dashed" : ""}`}
          style={{
            width: `${Math.round(view.progress.fraction * 100)}%`,
            background: view.progress.dashed
              ? `repeating-linear-gradient(90deg, ${view.progress.color} 0 6px, transparent 6px 10px)`
              : view.progress.color,
          }}
        />
      </div>
    </div>
    {controlBarVisible && (
      <div className="hud-bar" onMouseEnter={keepControlBar}>
        {view.status !== null && view.mode !== "done" ? (
          <span className="hud-status" role="status" style={{ color: view.status.color }}>
            {view.status.text}
          </span>
        ) : view.mode === "done" ? (
          <>
            <span className="hud-status" style={{ color: view.status?.color }}>
              {view.status?.text}
            </span>
            <button className="hud-btn hud-primary hud-primary-done" type="button" onClick={backToPlayer}>
              {/* Until the activity is recorded there is no summary to promise. */}
              {player === null ? "Open summary" : "Open Player"}
            </button>
          </>
        ) : (
          <>
            {view.paused ? (
              <button
                className="hud-btn hud-primary"
                type="button"
                aria-label="Resume ride"
                onClick={() => act(playerActions.resumeRide())}
              >
                <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                  <path d="M8 4.5v15l12-7.5z" />
                </svg>
                <span>resume</span>
              </button>
            ) : (
              <button
                className="hud-btn"
                type="button"
                aria-label={view.mode === "ready" ? "Start ride" : "Pause ride"}
                onClick={() =>
                  act(view.mode === "ready" ? playerActions.startRide() : playerActions.pauseRide())
                }
              >
                {view.mode === "ready" ? (
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                    <path d="M7 4.5v15l12-7.5z" />
                  </svg>
                ) : (
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                    <rect x="6" y="4.5" width="4" height="15" rx="1" />
                    <rect x="14" y="4.5" width="4" height="15" rx="1" />
                  </svg>
                )}
              </button>
            )}
            <button
              className="hud-btn"
              type="button"
              aria-label="Skip to next interval"
              disabled={view.mode === "ready"}
              onClick={() => act(playerActions.skipSegment())}
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                <path d="M5 4.5v15l10-7.5z" />
                <rect x="17" y="4.5" width="3" height="15" rx="1" />
              </svg>
            </button>
            <span className="hud-bar-divider" aria-hidden="true" />
            <span className="hud-intensity">
              <button
                className="hud-btn"
                type="button"
                aria-label="Decrease intensity"
                disabled={!view.ergEnabled || player === null}
                onClick={() => player && act(playerActions.setIntensity(player.intensity - 0.01))}
              >
                −
              </button>
              <span
                className="hud-intensity-value"
                style={{ color: view.intensityPct !== 100 ? "#d29922" : undefined }}
              >
                {view.intensityPct}%
              </span>
              <button
                className="hud-btn"
                type="button"
                aria-label="Increase intensity"
                disabled={!view.ergEnabled || player === null}
                onClick={() => player && act(playerActions.setIntensity(player.intensity + 0.01))}
              >
                +
              </button>
            </span>
            <button
              className={`hud-btn hud-erg ${view.ergEnabled ? "on" : "off"}`}
              type="button"
              aria-pressed={view.ergEnabled}
              aria-label={view.ergEnabled ? "ERG mode on" : "ERG mode off"}
              onClick={() => act(playerActions.setErg(!view.ergEnabled))}
            >
              ERG
            </button>
            <span className="hud-bar-divider" aria-hidden="true" />
            <button
              className="hud-btn"
              type="button"
              aria-label="Hide HUD; the Dock icon brings TrainerPro back"
              title="Hide HUD (Dock icon brings TrainerPro back)"
              onClick={hideHud}
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <path d="M5 9l7 7 7-7" />
              </svg>
            </button>
          </>
        )}
        <button className="hud-btn" type="button" aria-label="Back to full Player" onClick={backToPlayer}>
          <ExpandIcon />
        </button>
      </div>
    )}
    {view.caption !== null && (
      <div className="hud-caption" role="status">
        <span className="hud-caption-text">{view.caption}</span>
      </div>
    )}
    </div>
  );
}
