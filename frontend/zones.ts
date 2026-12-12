// Coggan power zones as the UI colours them, and the scale workouts are drawn
// on. Pure, so the mini HUD's view model and the ride image can be tested
// without React or Tauri.

/** The power scale always reaches this, so an easy workout looks easy. */
const POWER_AXIS_MIN_TOP_PCT = 130;
/** Room kept above the highest target, as a share of it. */
const POWER_AXIS_HEADROOM = 1.05;
/** Height of an open (no-target) block. It is a placeholder for time, not a
    target: the hatch and dashed outline say so, and it never joins the scale. */
export const OPEN_BLOCK_NOMINAL_PCT = 60;

/** Top of the power scale, in % of FTP, for the targets drawn on it. */
export function powerAxisMaxPct(targetPcts: number[]): number {
  return targetPcts.reduce((max, pct) => Math.max(max, pct), POWER_AXIS_MIN_TOP_PCT) * POWER_AXIS_HEADROOM;
}

/** Zone colour for a target or reading expressed as a percentage of FTP. */
export function zoneColor(pct: number): string {
  if (pct < 55) return "#6e7681"; // Z1 recovery
  if (pct <= 75) return "#388bfd"; // Z2 endurance
  if (pct <= 90) return "#3fb950"; // Z3 tempo
  if (pct <= 105) return "#d29922"; // Z4 threshold
  if (pct <= 120) return "#f0883e"; // Z5 vo2
  if (pct <= 150) return "#f85149"; // Z6 anaerobic
  return "#bc8cff"; // Z7 neuromuscular
}
