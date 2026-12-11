// Interval tree for the workout detail list: repeat blocks become "N×"
// groups whose children are one repetition's steps.

import type { WorkoutSegmentRow } from "./ipc";

export type IntervalNode =
  | { type: "single"; seg: WorkoutSegmentRow }
  | { type: "repeat"; reps: number; children: WorkoutSegmentRow[] };

/**
 * Rows that carry repeat positions are grouped by their block. Rows without
 * any repeat positions (cached before repeats were tracked, or from sources
 * that expand repeats) fall back to inferring repeats from identical steps.
 */
export function buildIntervalTree(segments: WorkoutSegmentRow[]): IntervalNode[] {
  return segments.some((s) => s.repeat)
    ? treeFromRepeatBlocks(segments)
    : inferTree(segments);
}

/**
 * Groups consecutive rows of one block. Only the innermost block is known
 * per row, so a group that does not cover its whole block (the outer steps
 * of a nested repeat) stays as single rows rather than a wrong count.
 */
function treeFromRepeatBlocks(segments: WorkoutSegmentRow[]): IntervalNode[] {
  const nodes: IntervalNode[] = [];
  let i = 0;
  while (i < segments.length) {
    const first = segments[i].repeat;
    if (!first) {
      nodes.push({ type: "single", seg: segments[i] });
      i += 1;
      continue;
    }
    let end = i + 1;
    while (end < segments.length && segments[end].repeat?.block_index === first.block_index) {
      end += 1;
    }
    const group = segments.slice(i, end);
    const last = group[group.length - 1].repeat!;
    const coversBlock = first.rep_number === 1 && last.rep_number === first.rep_count;
    if (coversBlock && first.rep_count > 1) {
      nodes.push({
        type: "repeat",
        reps: first.rep_count,
        children: group.filter((s) => s.repeat!.rep_number === 1),
      });
    } else {
      for (const seg of group) nodes.push({ type: "single", seg });
    }
    i = end;
  }
  return nodes;
}

function repKey(s: WorkoutSegmentRow): string {
  const { note, repeat, ...rest } = s;
  void note;
  void repeat;
  return JSON.stringify(rest);
}

/** Runs of identical single steps and repeated (on, off) pairs. */
function inferTree(segments: WorkoutSegmentRow[]): IntervalNode[] {
  const nodes: IntervalNode[] = [];
  let i = 0;
  while (i < segments.length) {
    const a = repKey(segments[i]);
    // Run of identical single steps.
    if (i + 1 < segments.length && repKey(segments[i + 1]) === a) {
      let k = 1;
      while (i + k < segments.length && repKey(segments[i + k]) === a) k += 1;
      nodes.push({ type: "repeat", reps: k, children: [segments[i]] });
      i += k;
      continue;
    }
    // Repeated (on, off) pairs.
    if (i + 1 < segments.length) {
      const b = repKey(segments[i + 1]);
      let reps = 1;
      let j = i + 2;
      while (
        j + 1 < segments.length &&
        repKey(segments[j]) === a &&
        repKey(segments[j + 1]) === b
      ) {
        reps += 1;
        j += 2;
      }
      if (reps >= 2) {
        nodes.push({ type: "repeat", reps, children: [segments[i], segments[i + 1]] });
        i = j;
        continue;
      }
    }
    nodes.push({ type: "single", seg: segments[i] });
    i += 1;
  }
  return nodes;
}
