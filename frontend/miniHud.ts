// View model for the mini HUD: everything the 400×100 strip shows, derived
// from the same store state the Player uses. Pure, so the state rules
// (what turns amber, red, or green; when the bar pins) are unit-testable.

import type {
  ActivitySummary,
  DeviceStatusEvent,
  PlayerMeasurement,
  PlayerState,
  SegmentRepeat,
  WorkoutSegmentRow,
} from "./ipc";
import { fmtDuration } from "./ipc";
import { zoneColor } from "./zones";

/** Seconds before an interval boundary at which its clock turns amber. */
export const HUD_ENDING_LEAD_S = 5;
/** A reading within this fraction of its target is "hold", as in the Player. */
export const HUD_ON_TARGET_TOLERANCE = 0.05;
/** How long the finished HUD holds the totals before the summary opens. */
export const HUD_DONE_HOLD_S = 4;
/** From this length a clock reads h:mm:ss, too wide for its cell of the
    400 px strip at the full size, so the cell turns compact. */
const HUD_CLOCK_HOURS_FROM_S = 3600;
/** Colours shared with the app theme (`styles.css` tokens). */
export const HUD_COLOR_NEUTRAL = "#e6edf3";
export const HUD_COLOR_MUTED = "#8b949e";
export const HUD_COLOR_CHANGED = "#d29922"; // rider changed something
export const HUD_COLOR_FAULT = "#f85149"; // a sensor problem
export const HUD_COLOR_DONE = "#3fb950";
const PERCENT_SCALE = 100;
/** Width of a `wide` cell relative to the others: room for a compact h:mm:ss
    in the five-cell totals, while the other cells still fit their labels. */
const HUD_WIDE_CELL_FR = 1.5;

export type HudMode = "empty" | "ready" | "riding" | "paused" | "reconnecting" | "done";

/** What the rider should do to meet the target: more, less, or stay. */
export type HudGuidance = "up" | "down" | "hold";

export interface HudCell {
  value: string;
  label: string;
  /** Direction glyph before the value, when a target exists and a reading
      is live. Shape carries it, so it never competes with the colours. */
  guidance?: HudGuidance;
  /** Colour of the value; the label takes `labelColor` when set. */
  color: string;
  labelColor?: string;
  /** Dim the whole cell (paused sensors, a target ERG is not holding). */
  dimmed?: boolean;
  /** A red dot before the label marks a sensor fault. */
  fault?: boolean;
  /** A smaller value, so a long one (an h:mm:ss clock) fits its cell. */
  compact?: boolean;
  /** A wider column, for a value that outgrows an equal share of the strip. */
  wide?: boolean;
}

/** The line under the cells: the interval's target, always. Its right side
    holds one item: the next interval's target in the interval's last
    seconds, otherwise the rep count inside a repeat block. */
export interface HudStrip {
  target: string;
  targetColor: string;
  next: string | null;
  rep: { number: number; count: number } | null;
}

export interface HudStatus {
  text: string;
  color: string;
}

export interface HudView {
  mode: HudMode;
  /** Border tint; transparent-ish white when nothing is going on. */
  accent: string;
  cells: HudCell[];
  progress: { fraction: number; color: string; dashed: boolean };
  /** The control bar stays up without hover. */
  barPinned: boolean;
  /** Text for the bar slot, replacing the controls while present. */
  status: HudStatus | null;
  /** Target line under the cells; absent when there is no ride to steer. */
  strip: HudStrip | null;
  /** Workout text cue for the caption below the strip. */
  caption: string | null;
  intensityPct: number;
  ergEnabled: boolean;
  paused: boolean;
}

export interface HudInput {
  player: PlayerState | null;
  measurement: PlayerMeasurement | null;
  /** Rider's FTP for the zone colour; null leaves power uncoloured. */
  ftpW: number | null;
  /** Planned length of the current interval, for the progress line. */
  segmentDurationS: number | null;
  /** The interval after the current one, for the strip's preview. */
  nextSegment: WorkoutSegmentRow | null;
  /** The current interval's place in its repeat block, if it has one. */
  segmentRepeat: SegmentRepeat | null;
  trainer: DeviceStatusEvent | null;
  hrm: DeviceStatusEvent | null;
  /** Set once the ride is recorded; the HUD then shows totals. */
  summary: ActivitySummary | null;
  /** A workout text cue still within its display time, if any. */
  cue: string | null;
  /** The latest error from a HUD action, shown in the bar slot. */
  error: string | null;
  /** Interval clock counts up instead of down (click to toggle). */
  showIntervalElapsed: boolean;
  /** Whole seconds until the finished HUD opens the summary. */
  doneHoldRemainingS: number | null;
}

const EMPTY_PROGRESS = { fraction: 0, color: HUD_COLOR_MUTED, dashed: false };

function dash(value: number | null | undefined): string {
  return value === null || value === undefined ? "–" : String(value);
}

/** Up when the reading is short of the target, down when over, else hold. */
export function guidance(reading: number | null, target: number | null): HudGuidance | undefined {
  if (reading === null || target === null || target <= 0) return undefined;
  const tolerance = target * HUD_ON_TARGET_TOLERANCE;
  if (reading < target - tolerance) return "up";
  if (reading > target + tolerance) return "down";
  return "hold";
}

const POWER_WORDS: Record<HudGuidance, string> = { up: "push", down: "ease", hold: "hold" };
const CADENCE_WORDS: Record<HudGuidance, string> = { up: "spin up", down: "slow", hold: "hold" };

/** The strip's target: the runtime's own watts, so intensity is already in
    them, and the cadence target when the interval has one. */
function targetText(mode: HudMode, targetW: number | null, cadenceRpm: number | null): string {
  const cadence = cadenceRpm !== null ? ` · ${cadenceRpm} rpm` : "";
  if (targetW !== null) return `${targetW} W${cadence}`;
  // Before the start the runtime has set no target yet; that is not "open".
  return mode === "ready" ? "–" : `open${cadence}`;
}

/** The next interval's starting target at the current intensity. */
function nextTargetText(
  next: WorkoutSegmentRow | null,
  ftpW: number | null,
  intensity: number,
): string | null {
  if (next === null) return null;
  if (next.kind === "freeride") return "next open";
  if (ftpW === null || ftpW <= 0) return null;
  return `next ${Math.round((next.start_pct / PERCENT_SCALE) * ftpW * intensity)} W`;
}

function powerColor(power: number | null, ftpW: number | null): string {
  if (power === null) return HUD_COLOR_MUTED;
  if (ftpW === null || ftpW <= 0) return HUD_COLOR_NEUTRAL;
  return zoneColor((power / ftpW) * PERCENT_SCALE);
}

function doneStatus(doneHoldRemainingS: number | null): HudStatus {
  return {
    text:
      doneHoldRemainingS === null
        ? "Workout complete"
        : `Workout complete · summary in ${doneHoldRemainingS} s`,
    color: HUD_COLOR_DONE,
  };
}

function tssCell(tss: number | null): HudCell {
  return {
    value: tss === null ? "–" : String(Math.round(tss)),
    label: "tss · done",
    color: HUD_COLOR_DONE,
    labelColor: HUD_COLOR_DONE,
  };
}

function doneView(cells: HudCell[], doneHoldRemainingS: number | null): HudView {
  return {
    mode: "done",
    accent: HUD_COLOR_DONE,
    cells,
    progress: { fraction: 1, color: HUD_COLOR_DONE, dashed: false },
    barPinned: true,
    status: doneStatus(doneHoldRemainingS),
    strip: null,
    caption: null,
    intensityPct: PERCENT_SCALE,
    ergEnabled: true,
    paused: false,
  };
}

function rideTimeCell(rideTimeS: number): HudCell {
  return {
    value: fmtDuration(rideTimeS),
    label: "ride time",
    color: HUD_COLOR_NEUTRAL,
    compact: rideTimeS >= HUD_CLOCK_HOURS_FROM_S,
    wide: true,
  };
}

/** Grid columns for a row of cells: equal shares, except the wide ones. */
export function hudGridColumns(cells: HudCell[]): string {
  return cells.map((cell) => `minmax(0, ${cell.wide ? HUD_WIDE_CELL_FR : 1}fr)`).join(" ");
}

/** Totals of the recorded activity. */
function recordedCells(summary: ActivitySummary): HudCell[] {
  return [
    { value: dash(summary.average_power_w), label: "avg watts", color: HUD_COLOR_NEUTRAL },
    { value: dash(summary.normalized_power_w), label: "np", color: HUD_COLOR_NEUTRAL },
    rideTimeCell(summary.timer_s),
    { value: dash(summary.average_heart_rate_bpm), label: "avg bpm", color: HUD_COLOR_NEUTRAL },
    tssCell(summary.training_stress_score),
  ];
}

/** Live totals of a finished ride whose activity is not recorded yet, or
    could not be. The player state has no average heart rate. */
function finishedCells(player: PlayerState): HudCell[] {
  return [
    { value: dash(player.average_power_w), label: "avg watts", color: HUD_COLOR_NEUTRAL },
    { value: dash(player.normalized_power_w), label: "np", color: HUD_COLOR_NEUTRAL },
    rideTimeCell(player.ride_s),
    tssCell(player.training_stress_score),
  ];
}

export function hudView(input: HudInput): HudView {
  const {
    player,
    measurement,
    ftpW,
    segmentDurationS,
    nextSegment,
    segmentRepeat,
    trainer,
    hrm,
    summary,
    cue,
    error,
    showIntervalElapsed,
    doneHoldRemainingS,
  } = input;
  if (summary !== null && player === null) {
    return doneView(recordedCells(summary), doneHoldRemainingS);
  }
  if (player !== null && player.phase === "finished") {
    // No summary is promised until the activity is recorded: saving may
    // still fail, and the full window is then where the error shows.
    return doneView(finishedCells(player), null);
  }
  if (player === null) {
    return {
      mode: "empty",
      accent: "rgba(255, 255, 255, 0.10)",
      cells: [],
      progress: EMPTY_PROGRESS,
      barPinned: true,
      status: { text: "No ride loaded", color: HUD_COLOR_MUTED },
      strip: null,
      caption: null,
      intensityPct: PERCENT_SCALE,
      ergEnabled: true,
      paused: false,
    };
  }

  const reconnecting = trainer?.status === "reconnecting";
  const paused = player.phase === "paused";
  const mode: HudMode = reconnecting
    ? "reconnecting"
    : paused
      ? "paused"
      : player.phase === "ready"
        ? "ready"
        : "riding";
  const live = mode === "riding";
  const power = live ? (measurement?.power_smoothed_3s_w ?? measurement?.power_w ?? null) : null;
  const cadence = live ? (measurement?.cadence_rpm ?? null) : null;
  const hrmLost = hrm !== null && hrm.name !== null && hrm.status !== "connected";
  const heartRate = hrmLost ? null : (measurement?.heart_rate_bpm ?? null);
  const target = player.target_power_w;
  const intensityPct = Math.round(player.intensity * PERCENT_SCALE);
  const open = target === null;
  const zone = live ? powerColor(power, ftpW) : HUD_COLOR_MUTED;

  const ending =
    live && player.seg_idx !== null && player.seg_remaining_s <= HUD_ENDING_LEAD_S;
  const next = ending ? nextTargetText(nextSegment, ftpW, player.intensity) : null;
  // Elapsed needs the interval's planned length; without it the clock
  // stays on remaining.
  const intervalElapsedS =
    showIntervalElapsed && segmentDurationS !== null
      ? Math.max(0, segmentDurationS - player.seg_remaining_s)
      : null;
  const intervalLabel =
    reconnecting || paused
      ? "paused"
      : mode === "ready"
        ? "ready"
        : intervalElapsedS !== null
          ? "elapsed"
          : "interval";
  const intervalLabelColor = reconnecting || paused ? HUD_COLOR_CHANGED : HUD_COLOR_MUTED;

  const powerGuidance = guidance(power, target);
  const cadenceTarget = player.target_cadence_rpm;
  const cadenceGuidance = guidance(cadence, cadenceTarget);
  // The target cell is gone: the watts and rpm cells say what to do about
  // it. ERG off replaces the word, since the rider is steering by hand.
  const powerLabel = reconnecting
    ? "trainer"
    : !player.erg_enabled && !open
      ? "watts · erg off"
      : open
        ? "watts · open"
        : powerGuidance !== undefined
          ? `watts · ${POWER_WORDS[powerGuidance]}`
          : "watts";
  const cadenceLabel =
    cadenceTarget !== null && cadenceGuidance !== undefined
      ? `rpm · ${CADENCE_WORDS[cadenceGuidance]}`
      : cadenceTarget !== null
        ? `rpm · ${cadenceTarget} target`
        : "rpm";

  const intervalClockS = intervalElapsedS ?? Math.max(0, player.seg_remaining_s);

  const cells: HudCell[] = [
    reconnecting
      ? { value: "–", label: powerLabel, color: HUD_COLOR_MUTED, labelColor: HUD_COLOR_FAULT, fault: true }
      : {
          value: dash(power),
          label: powerLabel,
          guidance: powerGuidance,
          color: zone,
          labelColor: !player.erg_enabled && !open ? HUD_COLOR_CHANGED : undefined,
          dimmed: paused,
        },
    {
      value: dash(cadence),
      label: cadenceLabel,
      guidance: cadenceGuidance,
      color: cadence === null ? HUD_COLOR_MUTED : HUD_COLOR_NEUTRAL,
      dimmed: paused,
    },
    hrmLost
      ? { value: "–", label: "hrm lost", color: HUD_COLOR_MUTED, labelColor: HUD_COLOR_FAULT, fault: true }
      : { value: dash(heartRate), label: "bpm", color: heartRate === null ? HUD_COLOR_MUTED : HUD_COLOR_NEUTRAL, dimmed: paused },
    {
      value: fmtDuration(intervalClockS),
      label: intervalLabel,
      compact: intervalClockS >= HUD_CLOCK_HOURS_FROM_S,
      color: ending ? HUD_COLOR_CHANGED : HUD_COLOR_NEUTRAL,
      labelColor: intervalLabelColor,
    },
  ];

  const fraction =
    segmentDurationS !== null && segmentDurationS > 0
      ? Math.min(1, Math.max(0, 1 - player.seg_remaining_s / segmentDurationS))
      : 0;
  const progressColor = reconnecting
    ? HUD_COLOR_FAULT
    : paused
      ? HUD_COLOR_CHANGED
      : open
        ? HUD_COLOR_MUTED
        : zone;

  const accent = reconnecting
    ? HUD_COLOR_FAULT
    : paused
      ? HUD_COLOR_CHANGED
      : "rgba(255, 255, 255, 0.10)";

  const status: HudStatus | null = reconnecting
    ? { text: `Reconnecting to ${trainer?.name ?? "trainer"}…`, color: HUD_COLOR_FAULT }
    : error !== null
      ? { text: error, color: HUD_COLOR_FAULT }
      : null;

  return {
    mode,
    accent,
    cells,
    progress: { fraction, color: progressColor, dashed: open },
    barPinned: reconnecting || paused || mode === "ready",
    status,
    strip: {
      target: targetText(mode, target, cadenceTarget),
      targetColor: player.erg_enabled ? HUD_COLOR_NEUTRAL : HUD_COLOR_CHANGED,
      next,
      rep:
        next === null && segmentRepeat !== null
          ? { number: segmentRepeat.rep_number, count: segmentRepeat.rep_count }
          : null,
    },
    caption: cue,
    intensityPct,
    ergEnabled: player.erg_enabled,
    paused,
  };
}

