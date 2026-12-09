// Rows of the Player's lap table: one per finished workout-segment attempt,
// then the interval being ridden, then the intervals still to come. Pure, so
// every edge case can be tested without React or Tauri.

import type { PlayerState, WorkoutSegmentResult, WorkoutSegmentRow } from "./ipc";
import { fmtDuration } from "./ipc";
import { zoneColor } from "./zones";

const PERCENT_SCALE = 100;
const TARGET_OPEN = "open";

export type LapRowState = "done" | "current" | "upcoming";

export interface LapRow {
  key: string;
  state: LapRowState;
  name: string;
  /** "2nd", "3rd", … when a backward Go To re-rides the interval. */
  attemptLabel: string | null;
  skipped: boolean;
  /** Planned length, or "ridden of planned" for a skipped attempt. */
  duration: string;
  /** Watts, "start→end" for a ramp, or "open" without a target. */
  target: string;
  targetCadence: string | null;
  /** "105 %" on the current row when intensity moves its target. */
  intensityLabel: string | null;
  /** Averages over the attempt; for the current row, so far. */
  averagePowerW: number | null;
  averageCadenceRpm: number | null;
  averageHeartRateBpm: number | null;
  /** Zone colour of the average watts; null leaves it uncoloured. */
  powerColor: string | null;
  /** Zone colour of the planned intensity, for the row's dot. */
  zoneColor: string;
}

export interface LapTableInput {
  segments: WorkoutSegmentRow[];
  /** This session's finished attempts, in the order they ended. */
  results: WorkoutSegmentResult[];
  player: PlayerState | null;
  ftpW: number | null;
}

function ordinal(n: number): string {
  const tens = n % 100;
  if (tens >= 11 && tens <= 13) return `${n}th`;
  switch (n % 10) {
    case 1:
      return `${n}st`;
    case 2:
      return `${n}nd`;
    case 3:
      return `${n}rd`;
    default:
      return `${n}th`;
  }
}

function segmentName(segment: WorkoutSegmentRow | undefined, index: number): string {
  return segment?.label || `Interval ${index + 1}`;
}

function watts(pct: number, ftpW: number | null, intensity: number): string {
  return ftpW && ftpW > 0
    ? String(Math.round((pct / PERCENT_SCALE) * ftpW * intensity))
    : `${Math.round(pct * intensity)}%`;
}

/** The planned target, scaled by `intensity` (1 for planned values). */
function plannedTarget(
  segment: WorkoutSegmentRow | undefined,
  ftpW: number | null,
  intensity: number,
): string {
  if (!segment || segment.kind === "freeride") return TARGET_OPEN;
  if (segment.kind === "ramp" && segment.start_pct !== segment.end_pct) {
    return `${watts(segment.start_pct, ftpW, intensity)}→${watts(segment.end_pct, ftpW, intensity)}`;
  }
  return watts(segment.start_pct, ftpW, intensity);
}

function plannedZoneColor(segment: WorkoutSegmentRow | undefined): string {
  if (!segment || segment.kind === "freeride") return zoneColor(0);
  return zoneColor((segment.start_pct + segment.end_pct) / 2);
}

function powerColor(powerW: number | null, ftpW: number | null): string | null {
  if (powerW === null || !ftpW || ftpW <= 0) return null;
  return zoneColor((powerW / ftpW) * PERCENT_SCALE);
}

function cadenceLabel(segment: WorkoutSegmentRow | undefined): string | null {
  return segment?.cadence_rpm != null ? `${segment.cadence_rpm} rpm` : null;
}

function doneRow(
  result: WorkoutSegmentResult,
  segments: WorkoutSegmentRow[],
  ftpW: number | null,
): LapRow {
  const segment = segments[result.segment_index];
  return {
    key: `done-${result.segment_index}-${result.attempt}`,
    state: "done",
    name: segmentName(segment, result.segment_index),
    attemptLabel: result.attempt > 1 ? ordinal(result.attempt) : null,
    skipped: result.skipped,
    duration: result.skipped
      ? `${fmtDuration(result.ridden_duration_s)} of ${fmtDuration(result.planned_duration_s)}`
      : fmtDuration(result.planned_duration_s),
    target: plannedTarget(segment, ftpW, 1),
    targetCadence: cadenceLabel(segment),
    intensityLabel: null,
    averagePowerW: result.average_power_w,
    averageCadenceRpm: result.average_cadence_rpm,
    averageHeartRateBpm: result.average_heart_rate_bpm,
    powerColor: powerColor(result.average_power_w, ftpW),
    zoneColor: plannedZoneColor(segment),
  };
}

function currentRow(
  player: PlayerState,
  index: number,
  segments: WorkoutSegmentRow[],
  results: WorkoutSegmentResult[],
  ftpW: number | null,
): LapRow {
  const segment = segments[index];
  const attempt = results.filter((r) => r.segment_index === index).length + 1;
  const intensityPct = Math.round(player.intensity * PERCENT_SCALE);
  const steady = segment?.kind === "steady" || (segment?.kind === "ramp" && segment.start_pct === segment.end_pct);
  // A steady target is the runtime's own, already scaled by intensity.
  const target =
    steady && player.target_power_w !== null
      ? String(player.target_power_w)
      : plannedTarget(segment, ftpW, player.intensity);
  return {
    key: "current",
    state: "current",
    name: segmentName(segment, index),
    attemptLabel: attempt > 1 ? ordinal(attempt) : null,
    skipped: false,
    duration: segment ? fmtDuration(segment.duration_s) : "",
    target,
    targetCadence: player.target_cadence_rpm !== null ? `${player.target_cadence_rpm} rpm` : null,
    intensityLabel: intensityPct !== PERCENT_SCALE && target !== TARGET_OPEN ? `${intensityPct} %` : null,
    averagePowerW: player.seg_average_power_w,
    averageCadenceRpm: player.seg_average_cadence_rpm,
    averageHeartRateBpm: player.seg_average_heart_rate_bpm,
    powerColor: powerColor(player.seg_average_power_w, ftpW),
    zoneColor: plannedZoneColor(segment),
  };
}

function upcomingRow(segments: WorkoutSegmentRow[], index: number, ftpW: number | null): LapRow {
  const segment = segments[index];
  return {
    key: `upcoming-${index}`,
    state: "upcoming",
    name: segmentName(segment, index),
    attemptLabel: null,
    skipped: false,
    duration: fmtDuration(segment.duration_s),
    target: plannedTarget(segment, ftpW, 1),
    targetCadence: cadenceLabel(segment),
    intensityLabel: null,
    averagePowerW: null,
    averageCadenceRpm: null,
    averageHeartRateBpm: null,
    powerColor: null,
    zoneColor: plannedZoneColor(segment),
  };
}

export function lapTableRows({ segments, results, player, ftpW }: LapTableInput): LapRow[] {
  const rows = results.map((result) => doneRow(result, segments, ftpW));
  const index = player && player.phase !== "finished" ? player.seg_idx : null;
  if (player && index !== null) {
    rows.push(currentRow(player, index, segments, results, ftpW));
    for (let next = index + 1; next < segments.length; next++) {
      rows.push(upcomingRow(segments, next, ftpW));
    }
  }
  return rows;
}
