// Rows of the Player's lap table: one per finished workout-segment attempt,
// then the interval being ridden, then the intervals still to come. Repeat
// blocks fold around the rep being ridden. Pure, so every edge case can be
// tested without React or Tauri.

import type { PlayerState, WorkoutSegmentResult, WorkoutSegmentRow } from "./ipc";
import { fmtDuration } from "./ipc";
import { zoneColor } from "./zones";

const PERCENT_SCALE = 100;
const TARGET_OPEN = "open";

export type LapRowState = "done" | "current" | "upcoming";

export interface LapRow {
  key: string;
  state: LapRowState;
  /** Index into the workout's segments. */
  segmentIndex: number;
  /** Seconds ridden in this attempt; for the current row, so far. */
  riddenDurationS: number;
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
    segmentIndex: result.segment_index,
    riddenDurationS: result.ridden_duration_s,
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
    segmentIndex: index,
    riddenDurationS: segment ? Math.max(0, segment.duration_s - player.seg_remaining_s) : 0,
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
    segmentIndex: index,
    riddenDurationS: 0,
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

/** A repeat block's title line: its steps and where the rider is in it. */
export interface LapBlockHeader {
  kind: "block";
  key: string;
  /** One rep's step names, e.g. "Interval + Recovery". */
  name: string;
  /** "rep 3 of 9", "done", or "9 reps". */
  progress: string;
  /** One state per rep, for the progress bars. */
  reps: LapRowState[];
}

/** Several reps of a block collapsed into one clickable row. */
export interface LapFold {
  kind: "fold";
  /** Stable while the reps it covers change, so expansion survives. */
  key: string;
  state: "done" | "upcoming" | "mixed";
  label: string;
  /** Average watts of the hardest step, or the planned time left. */
  detail: string | null;
  expanded: boolean;
}

export type LapEntry = { kind: "row"; row: LapRow } | LapBlockHeader | LapFold;

interface BlockShape {
  firstSegmentIndex: number;
  segmentsPerRep: number;
  repCount: number;
}

/** Blocks whose segments are contiguous. A block holding a nested repeat
    is not, and its rows show unfolded. */
function foldableBlocks(segments: WorkoutSegmentRow[]): Map<number, BlockShape> {
  const indices = new Map<number, number[]>();
  segments.forEach((segment, index) => {
    const repeat = segment.repeat;
    if (!repeat) return;
    indices.set(repeat.block_index, [...(indices.get(repeat.block_index) ?? []), index]);
  });
  const blocks = new Map<number, BlockShape>();
  for (const [blockIndex, list] of indices) {
    const repCount = segments[list[0]].repeat!.rep_count;
    const contiguous = list.every((index, i) => index === list[0] + i);
    if (contiguous && repCount > 0 && list.length % repCount === 0) {
      blocks.set(blockIndex, {
        firstSegmentIndex: list[0],
        segmentsPerRep: list.length / repCount,
        repCount,
      });
    }
  }
  return blocks;
}

function repOf(row: LapRow, segments: WorkoutSegmentRow[]): number {
  return segments[row.segmentIndex]?.repeat?.rep_number ?? 0;
}

function repRange(first: number, last: number): string {
  return first === last ? `Rep ${first}` : `Reps ${first}–${last}`;
}

/** Duration-weighted average watts of the block's hardest step across the
    finished rows given, with that step's name. */
function hardestStepAverage(
  rows: LapRow[],
  segments: WorkoutSegmentRow[],
  block: BlockShape,
): string | null {
  let hardest = 0;
  for (let p = 1; p < block.segmentsPerRep; p++) {
    const candidate = segments[block.firstSegmentIndex + p];
    const best = segments[block.firstSegmentIndex + hardest];
    if (Math.max(candidate.start_pct, candidate.end_pct) > Math.max(best.start_pct, best.end_pct)) {
      hardest = p;
    }
  }
  let weightedW = 0;
  let seconds = 0;
  for (const row of rows) {
    const position = (row.segmentIndex - block.firstSegmentIndex) % block.segmentsPerRep;
    if (row.state !== "done" || position !== hardest || row.averagePowerW === null) continue;
    weightedW += row.averagePowerW * row.riddenDurationS;
    seconds += row.riddenDurationS;
  }
  if (seconds <= 0) return null;
  const name = segmentName(segments[block.firstSegmentIndex + hardest], hardest).toLowerCase();
  return `avg ${name} ${Math.round(weightedW / seconds)} W`;
}

function fold(
  key: string,
  rows: LapRow[],
  segments: WorkoutSegmentRow[],
  block: BlockShape,
  expanded: ReadonlySet<string>,
): LapEntry[] {
  if (rows.length === 0) return [];
  const reps = rows.map((row) => repOf(row, segments));
  const first = Math.min(...reps);
  const last = Math.max(...reps);
  const state = rows.every((row) => row.state === "done")
    ? "done"
    : rows.every((row) => row.state === "upcoming")
      ? "upcoming"
      : "mixed";
  const repsLeft = last - first + 1;
  const label =
    state === "done"
      ? `${repRange(first, last)} done`
      : state === "upcoming"
        ? repsLeft === 1
          ? `${repRange(first, last)} to go`
          : `${repRange(first, last)} · ${repsLeft} to go`
        : repRange(first, last);
  const plannedS = rows.reduce((sum, row) => sum + (segments[row.segmentIndex]?.duration_s ?? 0), 0);
  const detail =
    state === "done"
      ? hardestStepAverage(rows, segments, block)
      : state === "upcoming"
        ? fmtDuration(plannedS)
        : null;
  const isExpanded = expanded.has(key);
  const entry: LapFold = { kind: "fold", key, state, label, detail, expanded: isExpanded };
  return [entry, ...(isExpanded ? rows.map((row): LapEntry => ({ kind: "row", row })) : [])];
}

function blockEntries(
  /** Unique per run of the block's rows, e.g. "3" or "3-1" for its second run. */
  blockKey: string,
  rows: LapRow[],
  segments: WorkoutSegmentRow[],
  block: BlockShape,
  expanded: ReadonlySet<string>,
): LapEntry[] {
  const name = segments
    .slice(block.firstSegmentIndex, block.firstSegmentIndex + block.segmentsPerRep)
    .map((segment, p) => segmentName(segment, block.firstSegmentIndex + p))
    .join(" + ");
  const current = rows.find((row) => row.state === "current");
  const currentRep = current ? repOf(current, segments) : null;
  const allDone = rows.every((row) => row.state === "done");
  const reps: LapRowState[] = Array.from({ length: block.repCount }, (_, i) => {
    const rep = i + 1;
    if (currentRep !== null) return rep < currentRep ? "done" : rep === currentRep ? "current" : "upcoming";
    return allDone ? "done" : "upcoming";
  });
  const header: LapBlockHeader = {
    kind: "block",
    key: `block-${blockKey}`,
    name: `${block.repCount} × ${name}`,
    progress:
      currentRep !== null
        ? `rep ${currentRep} of ${block.repCount}`
        : allDone
          ? "done"
          : `${block.repCount} reps`,
    reps,
  };
  if (currentRep === null) {
    return [header, ...fold(`fold-${blockKey}-all`, rows, segments, block, expanded)];
  }
  return [
    header,
    ...fold(
      `fold-${blockKey}-before`,
      rows.filter((row) => repOf(row, segments) < currentRep),
      segments,
      block,
      expanded,
    ),
    ...rows
      .filter((row) => repOf(row, segments) === currentRep)
      .map((row): LapEntry => ({ kind: "row", row })),
    ...fold(
      `fold-${blockKey}-after`,
      rows.filter((row) => repOf(row, segments) > currentRep),
      segments,
      block,
      expanded,
    ),
  ];
}

/** The lap table's rows with each repeat block folded: a header, the rep
    being ridden in full, and the reps before and after it as one fold each.
    A block the rider is not in folds whole. Folds named in `expanded` also
    list their rows. */
export function lapTableEntries(
  input: LapTableInput,
  expanded: ReadonlySet<string> = new Set(),
): LapEntry[] {
  const rows = lapTableRows(input);
  const blocks = foldableBlocks(input.segments);
  const entries: LapEntry[] = [];
  const runsSeen = new Map<number, number>();
  let i = 0;
  while (i < rows.length) {
    const blockIndex = input.segments[rows[i].segmentIndex]?.repeat?.block_index;
    const block = blockIndex !== undefined ? blocks.get(blockIndex) : undefined;
    if (blockIndex === undefined || block === undefined) {
      entries.push({ kind: "row", row: rows[i] });
      i += 1;
      continue;
    }
    let end = i;
    while (
      end < rows.length &&
      input.segments[rows[end].segmentIndex]?.repeat?.block_index === blockIndex
    ) {
      end += 1;
    }
    const run = runsSeen.get(blockIndex) ?? 0;
    runsSeen.set(blockIndex, run + 1);
    const blockKey = run === 0 ? String(blockIndex) : `${blockIndex}-${run}`;
    entries.push(...blockEntries(blockKey, rows.slice(i, end), input.segments, block, expanded));
    i = end;
  }
  return entries;
}
