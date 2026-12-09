import type { DeviceStatusEvent, PlayerState, WorkoutSegmentResult } from "./ipc";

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
): RideTimelineState {
  const next = forSession(state, player);
  return next.lastPhase === player.phase ? next : { ...next, lastPhase: player.phase };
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
  // Loss needs no notice here: the runtime's "Paused: trainer disconnected.
  // Reconnecting…" toast covers it. It sends nothing on recovery.
  if (recovered) return { state: next, notice: { level: "info", message: "Trainer reconnected" } };
  return { state: next, notice: null };
}
