// What the ride image says and the shape of its graph. Pure, so it can be
// tested without a canvas; `rideImageCanvas.ts` draws it.
//
// The blocks are the workout as the builder draws it: the prescribed targets,
// on the builder's scale and in its colours. The lines are what was measured.
// Both run on ridden time, so skipped segments and pauses are absent.

import { type ActivityRecording, type ActivitySummary, type RecordedSample, fmtDuration } from "./ipc";
import { OPEN_BLOCK_NOMINAL_PCT, powerAxisMaxPct, zoneColor } from "./zones";

export const GRAPH_WIDTH_PX = 1080;
export const GRAPH_HEIGHT_PX = 460;
const HEART_RATE_AXIS_MIN_BPM = 50;
const HEART_RATE_AXIS_MAX_BPM = 200;
/** Readings closer together than this are drawn as their mean, which only
    happens on rides too long to give every second its own place. */
const LINE_POINT_SPACING_PX = 2;
/** Seconds without a reading that a line still crosses. */
const LINE_BRIDGE_S = 5;
const PERCENT_SCALE = 100;

export type Point = [x: number, y: number];

export interface RideImageStat {
  label: string;
  value: string;
  unit: string | null;
}

export interface WorkoutBlock {
  x0: number;
  x1: number;
  color: string;
  /** Left to right, from `x0` to `x1`. */
  top: Point[];
  /** Nothing was prescribed here; drawn hatched, as the builder does. */
  open: boolean;
}

export interface RideImageModel {
  date: string;
  title: string;
  blocks: WorkoutBlock[];
  ftpY: number;
  /** Measured power on the blocks' scale, one line per unbroken stretch. */
  powerLines: Point[][];
  /** Measured heart rate, one line per unbroken stretch. */
  heartRateLines: Point[][];
  heartRateKey: string | null;
  headline: RideImageStat[];
  details: RideImageStat[];
}

const DAY = "(?:mon|tues?|wed(?:nes)?|thu(?:rs)?|fri|sat(?:ur)?|sun)(?:day)?";
const DATE_PREFIX = new RegExp(`^(?:\\d{4}-\\d{2}-\\d{2}(?:\\s+${DAY})?|${DAY})\\s*[-–—:]\\s+`, "i");

/** Plans often name a workout by its day ("2026-12-10 Thu - Easy spin"). The
    image already carries the date. */
export function rideImageTitle(workoutName: string): string {
  return workoutName.replace(DATE_PREFIX, "").trim() || workoutName;
}

const mean = (values: number[]) => values.reduce((sum, value) => sum + value, 0) / values.length;

interface PrescribedSegment {
  startS: number;
  endS: number;
  /** In % of FTP. Empty where nothing was prescribed. */
  targets: { timerS: number; pct: number }[];
}

/** The ridden segments with their targets. One skipped before its first
    reading has nothing to show. */
function prescribedSegments({ ftp_w: ftpW, segments, samples }: ActivityRecording): PrescribedSegment[] {
  return segments.flatMap(({ timer_start_s: startS, timer_duration_s: durationS }) => {
    const endS = startS + durationS;
    const ridden = samples.filter(({ timer_s: timerS }) => timerS >= startS && timerS < endS);
    if (ridden.length === 0) return [];
    const targets = ridden.flatMap(({ timer_s: timerS, target_power_w: watts }) =>
      watts === null ? [] : [{ timerS, pct: (watts / ftpW) * PERCENT_SCALE }]);
    return [{ startS, endS, targets }];
  });
}

function workoutBlock(
  { startS, endS, targets }: PrescribedSegment,
  x: (timerS: number) => number,
  y: (pct: number) => number,
): WorkoutBlock {
  const [x0, x1] = [x(startS), x(endS)];
  const open = targets.length === 0;
  const outline = open ? [{ timerS: startS, pct: OPEN_BLOCK_NOMINAL_PCT }] : targets;
  return {
    x0,
    x1,
    color: zoneColor(mean(outline.map(({ pct }) => pct))),
    top: [
      [x0, y(outline[0].pct)],
      ...outline.map(({ timerS, pct }): Point => [x(timerS), y(pct)]),
      [x1, y(outline[outline.length - 1].pct)],
    ],
    open,
  };
}

/** Measured values as lines, broken where readings are missing. */
function measuredLines(
  samples: RecordedSample[],
  read: (sample: RecordedSample) => number | null,
  x: (timerS: number) => number,
  y: (value: number) => number,
): Point[][] {
  const lines: Point[][] = [];
  let near: Point[] = [];
  let lastS = -Infinity;
  const place = () => {
    if (near.length > 0) lines[lines.length - 1].push([mean(near.map(([px]) => px)), y(mean(near.map(([, v]) => v)))]);
    near = [];
  };
  for (const sample of samples) {
    const value = read(sample);
    if (value === null) continue;
    const px = x(sample.timer_s);
    const broken = sample.timer_s - lastS > LINE_BRIDGE_S;
    if (broken || (near.length > 0 && px - near[0][0] >= LINE_POINT_SPACING_PX)) place();
    if (broken) lines.push([]);
    near.push([px, value]);
    lastS = sample.timer_s;
  }
  place();
  return lines;
}

function rideGraph(
  recording: ActivityRecording,
): Pick<RideImageModel, "blocks" | "ftpY" | "powerLines" | "heartRateLines"> {
  const { ftp_w: ftpW, samples } = recording;
  const durationS = recording.segments.reduce((total, segment) => total + segment.timer_duration_s, 0);
  const x = (timerS: number) => (Math.min(timerS, durationS) / Math.max(1, durationS)) * GRAPH_WIDTH_PX;

  const segments = prescribedSegments(recording);
  const maxPct = powerAxisMaxPct(segments.flatMap(({ targets }) => targets.map(({ pct }) => pct)));
  // Like the Player, power above the scale is pinned to its top rather than
  // rescaling the workout.
  const powerY = (pct: number) => GRAPH_HEIGHT_PX * (1 - Math.min(1, pct / maxPct));

  const rates = samples.flatMap(({ heart_rate_bpm: bpm }) => (bpm === null ? [] : [bpm]));
  const minBpm = rates.reduce((low, bpm) => Math.min(low, bpm), HEART_RATE_AXIS_MIN_BPM);
  const maxBpm = rates.reduce((high, bpm) => Math.max(high, bpm), HEART_RATE_AXIS_MAX_BPM);
  const heartRateY = (bpm: number) => GRAPH_HEIGHT_PX * (1 - (bpm - minBpm) / (maxBpm - minBpm));

  return {
    blocks: segments.map((segment) => workoutBlock(segment, x, powerY)),
    ftpY: powerY(PERCENT_SCALE),
    powerLines: measuredLines(samples, (s) => s.power_w, x, (watts) => powerY((watts / ftpW) * PERCENT_SCALE)),
    heartRateLines: measuredLines(samples, (s) => s.heart_rate_bpm, x, heartRateY),
  };
}

function stats(...entries: [label: string, value: number | string | null, unit?: string][]): RideImageStat[] {
  return entries.flatMap(([label, value, unit]) =>
    value === null ? [] : [{ label, value: value.toLocaleString("en-US"), unit: unit ?? null }]);
}

/** Measurements the ride does not have are left out rather than shown empty. */
export function rideImageModel(summary: ActivitySummary, recording: ActivityRecording): RideImageModel {
  const graph = rideGraph(recording);
  const { intensity_factor: intensity, training_stress_score: stress } = summary;
  return {
    date: new Date(summary.started_at_unix_ms).toLocaleDateString("en-US", {
      weekday: "long", month: "long", day: "numeric",
    }),
    title: rideImageTitle(summary.workout_name),
    ...graph,
    heartRateKey:
      graph.heartRateLines.length > 0 && summary.max_heart_rate_bpm !== null
        ? `Heart rate, max ${summary.max_heart_rate_bpm} bpm`
        : null,
    headline: stats(
      ["Time", fmtDuration(summary.timer_s)],
      ["Normalized power", summary.normalized_power_w, "W"],
      ["TSS", stress === null ? null : Math.round(stress)],
    ),
    details: stats(
      ["Intensity", intensity === null ? null : intensity.toFixed(2)],
      ["Work", summary.normalized_power_w === null ? null : summary.work_kj, "kJ"],
      ["Heart rate", summary.average_heart_rate_bpm, "bpm"],
      ["Cadence", recording.average_cadence_rpm, "rpm"],
    ),
  };
}
