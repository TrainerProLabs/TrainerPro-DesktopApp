import type { DeviceStatusEvent, PlayerState, WorkoutSegmentResult } from "./ipc";

/** A trainer loss reported this soon after riding turned to paused is the
    runtime's own auto-pause, which toasts the loss itself. The runtime's
    player state and the trainer's status arrive on separate events, in
    either order. */
const AUTO_PAUSE_CORRELATION_MS = 2_000;

/** A ride event worth telling the rider about, shown as a toast. */
export interface RideNotice {
  level: "info" | "warn" | "error";
  message: string;
}

/** The session's finished workout-segment attempts, in the order they ended,
    plus what is needed to notice the trainer coming back. */
export interface RideTimelineState {
  sessionId: string | null;
  results: WorkoutSegmentResult[];
  lastPhase: PlayerState["phase"] | null;
  lastTrainerStatus: DeviceStatusEvent["status"] | null;
  trainerLossActive: boolean;
  /** When riding last turned to paused, in ms since the epoch. */
  pausedAtMs: number | null;
}

export interface RideTimelineUpdate {
  state: RideTimelineState;
  notice: RideNotice | null;
}

export function createRideTimelineState(
  player: PlayerState | null = null,
): RideTimelineState {
  return {
    sessionId: player?.workout_session_id ?? null,
    results: [],
    lastPhase: player?.phase ?? null,
    lastTrainerStatus: null,
    trainerLossActive: false,
    pausedAtMs: null,
  };
}

function forSession(state: RideTimelineState, player: PlayerState): RideTimelineState {
  if (state.sessionId === player.workout_session_id) return state;
  return {
    ...createRideTimelineState(player),
    lastTrainerStatus: state.lastTrainerStatus,
  };
}

/** Phase changes raise no notice: the rider's own show in the controls, and
    the runtime's auto-pause on trainer loss sends its own toast. */
export function observePlayerState(
  state: RideTimelineState,
  player: PlayerState,
  nowMs = Date.now(),
): RideTimelineState {
  const next = forSession(state, player);
  if (next.lastPhase === player.phase) return next;
  const paused = next.lastPhase === "riding" && player.phase === "paused";
  return { ...next, lastPhase: player.phase, pausedAtMs: paused ? nowMs : next.pausedAtMs };
}

export function appendWorkoutSegmentResult(
  state: RideTimelineState,
  result: WorkoutSegmentResult,
): RideTimelineState {
  if (state.sessionId !== result.workout_session_id) return state;
  return { ...state, results: [...state.results, result] };
}

export function observeTrainerStatus(
  state: RideTimelineState,
  player: PlayerState | null,
  status: DeviceStatusEvent["status"],
  nowMs = Date.now(),
): RideTimelineUpdate {
  if (!player || player.phase === "ready" || player.phase === "finished") {
    return { state: { ...state, lastTrainerStatus: status }, notice: null };
  }
  if (state.lastTrainerStatus === null) {
    return { state: { ...state, lastTrainerStatus: status }, notice: null };
  }

  const lost = state.lastTrainerStatus === "connected" && status !== "connected";
  const recovered = state.trainerLossActive && status === "connected";
  const next = {
    ...state,
    lastTrainerStatus: status,
    trainerLossActive: lost ? true : recovered ? false : state.trainerLossActive,
  };
  // A loss while riding, or one that just auto-paused the ride, is covered
  // by the runtime's "Paused: trainer disconnected. Reconnecting…" toast. A
  // loss during the rider's own pause gets none, and the runtime sends
  // nothing on recovery.
  const autoPaused =
    state.pausedAtMs !== null && nowMs - state.pausedAtMs <= AUTO_PAUSE_CORRELATION_MS;
  if (lost && player.phase === "paused" && !autoPaused) {
    return { state: next, notice: { level: "warn", message: "Trainer disconnected" } };
  }
  if (recovered) return { state: next, notice: { level: "info", message: "Trainer reconnected" } };
  return { state: next, notice: null };
}
