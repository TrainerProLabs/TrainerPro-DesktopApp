// The cadence nagger's frontend rules: when the pacer must fall silent, and
// what the settings form accepts. The backend decides when to nag.

import type { CadenceNag, CadenceNagSettings, PlayerState } from "./ipc";

const PERCENT_SCALE = 100;

export interface PacerSounds {
  play: (direction: CadenceNag["direction"], targetCadenceRpm: number, volumePct: number) => void;
  stop: () => void;
}

/**
 * Plays a nag's pacer and silences it as soon as it no longer applies: the
 * ride pauses or ends, the rider leaves or restarts the interval, or the
 * nagger is turned off. Ticks are scheduled seconds ahead, so without this
 * they would carry on into whatever comes next.
 */
export function createCadencePacer(sounds: PacerSounds) {
  let riding: PlayerState | null = null;
  return {
    nag(nag: CadenceNag): void {
      if (nag.pacer_volume_pct === null) return;
      sounds.play(nag.direction, nag.target_cadence_rpm, nag.pacer_volume_pct);
    },
    /** Call with every player state, and when the nagger is switched. */
    observe(player: PlayerState | null, naggerEnabled: boolean): void {
      const previous = riding;
      riding = player?.phase === "riding" ? player : null;
      const sameInterval =
        riding !== null &&
        previous !== null &&
        riding.seg_idx === previous.seg_idx &&
        riding.elapsed_s >= previous.elapsed_s;
      if (!sameInterval || !naggerEnabled) sounds.stop();
    },
  };
}

/** Whether the rider asked the system for less motion; a nag then never shakes. */
export function prefersReducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

type NumericNagField = {
  [Field in keyof CadenceNagSettings]: CadenceNagSettings[Field] extends number ? Field : never;
}[keyof CadenceNagSettings];

/** Ranges the inputs offer, mirroring `CadenceNagSettings` in
    `backend/src/app_state.rs`, which has the last word. */
export const NAG_INPUT_RANGES: Record<NumericNagField, { min: number; max: number }> = {
  below_target_rpm: { min: 3, max: 25 },
  above_target_rpm: { min: 3, max: 25 },
  below_target_pct: { min: 3, max: 25 },
  above_target_pct: { min: 3, max: 25 },
  first_nag_delay_s: { min: 1, max: 10 },
  repeat_interval_s: { min: 5, max: 30 },
  pacer_volume_pct: { min: 5, max: 100 },
};
export const MAX_NAGS_CHOICES: (number | null)[] = [1, 3, 5, null];

/** What the rider has typed so far, by field. */
export type NagNumberDrafts = Partial<Record<NumericNagField, string>>;

/** Apply typed numbers: whole, inside the range, and unchanged where the text
    is not a number. */
export function withNagNumbers(
  settings: CadenceNagSettings,
  drafts: NagNumberDrafts,
): CadenceNagSettings {
  const next = { ...settings };
  for (const [field, text] of Object.entries(drafts) as [NumericNagField, string][]) {
    const value = Math.round(Number.parseFloat(text));
    if (Number.isNaN(value)) continue;
    const { min, max } = NAG_INPUT_RANGES[field];
    next[field] = Math.min(max, Math.max(min, value));
  }
  return next;
}

/** The readings that start a nag at `targetRpm`: at or below `low`, at or
    above `high`. Cadence is shown in whole rpm, so a limit between two
    readings takes the one beyond it. */
export function nagLimitsRpm(
  settings: CadenceNagSettings,
  targetRpm: number,
): { low: number; high: number } {
  const [below, above] =
    settings.limit_unit === "rpm"
      ? [settings.below_target_rpm, settings.above_target_rpm]
      : [
          (targetRpm * settings.below_target_pct) / PERCENT_SCALE,
          (targetRpm * settings.above_target_pct) / PERCENT_SCALE,
        ];
  return { low: Math.floor(targetRpm - below), high: Math.ceil(targetRpm + above) };
}
