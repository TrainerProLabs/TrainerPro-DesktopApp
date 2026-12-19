// The Cadence tab in Settings: when the nagger speaks up, and how.

import { useEffect, useState } from "react";
import {
  MAX_NAGS_CHOICES,
  NAG_INPUT_RANGES,
  nagLimitsRpm,
  withNagNumbers,
  type NagNumberDrafts,
} from "../cadenceNag";
import { ipc, type AppError, type CadenceNag, type CadenceNagSettings as NagSettings } from "../ipc";
import { isMuted, playPacer, stopPacer } from "../sounds";
import { useStore } from "../state";

/** Target used by the worked example and the pacer previews. */
const EXAMPLE_TARGET_RPM = 90;
const NEVER = "never";

export default function CadenceNagSettingsPanel() {
  const { settings, refreshSettings, pushToast } = useStore();
  // Edits are held locally until Save; `enabled` alone applies at once.
  const [choices, setChoices] = useState<Partial<NagSettings>>({});
  const [numbers, setNumbers] = useState<NagNumberDrafts>({});

  useEffect(() => stopPacer, []); // a preview ends with the tab

  if (!settings) return <p className="muted">Loading…</p>;
  const saved = settings.cadence_nag;
  const edited = withNagNumbers({ ...saved, ...choices }, numbers);
  const limits = nagLimitsRpm(edited, EXAMPLE_TARGET_RPM);
  const muted = isMuted();

  async function persist(next: NagSettings): Promise<boolean> {
    try {
      await ipc.updateSettings({ ...settings!, cadence_nag: next });
      await refreshSettings();
      return true;
    } catch (error) {
      pushToast("error", (error as AppError).message ?? String(error));
      return false;
    }
  }

  async function save() {
    if (!(await persist(edited))) return;
    setChoices({});
    setNumbers({});
    pushToast("info", "Settings saved");
  }

  function choose(choice: Partial<NagSettings>) {
    setChoices((current) => ({ ...current, ...choice }));
  }

  function numberInput(field: keyof typeof NAG_INPUT_RANGES, label: string) {
    const { min, max } = NAG_INPUT_RANGES[field];
    return (
      <label>
        {label}
        <input
          type="number"
          min={min}
          max={max}
          step={1}
          value={numbers[field] ?? String(saved[field])}
          onChange={(e) => setNumbers((current) => ({ ...current, [field]: e.target.value }))}
        />
      </label>
    );
  }

  function previewButton(direction: CadenceNag["direction"], label: string) {
    return (
      <button
        type="button"
        disabled={muted}
        onClick={() => playPacer(direction, EXAMPLE_TARGET_RPM, edited.pacer_volume_pct)}
      >
        ▶ {label}
      </button>
    );
  }

  return (
    <div className="form">
      <div className="setting-option">
        <label className="row gap">
          <input
            type="checkbox"
            checked={saved.enabled}
            onChange={(e) => void persist({ ...saved, enabled: e.target.checked })}
          />
          Nag me when I miss a cadence target
        </label>
        <span className="muted setting-description">
          Only intervals with a cadence target nag. The first 5 seconds and last 7 seconds of an
          interval are quiet. The Player has an on/off button for use during a ride.
        </span>
      </div>

      <label>
        Measure the limits in
        <select
          value={edited.limit_unit}
          onChange={(e) => choose({ limit_unit: e.target.value as NagSettings["limit_unit"] })}
        >
          <option value="rpm">rpm</option>
          <option value="percent">% of target</option>
        </select>
      </label>
      {edited.limit_unit === "rpm" ? (
        <div className="form-pair">
          {numberInput("below_target_rpm", "Too slow, rpm below")}
          {numberInput("above_target_rpm", "Too fast, rpm above")}
        </div>
      ) : (
        <div className="form-pair">
          {numberInput("below_target_pct", "Too slow, % below")}
          {numberInput("above_target_pct", "Too fast, % above")}
        </div>
      )}
      <p className="muted footnote" style={{ marginTop: 0 }}>
        With a {EXAMPLE_TARGET_RPM} rpm target, nagging starts at {limits.low} rpm or less and{" "}
        {limits.high} rpm or more.
      </p>

      <div className="form-pair">
        {numberInput("first_nag_delay_s", "First nag after (s)")}
        {numberInput("repeat_interval_s", "Repeat every (s)")}
      </div>
      <label>
        Give up after
        <select
          value={edited.max_nags ?? NEVER}
          onChange={(e) =>
            choose({ max_nags: e.target.value === NEVER ? null : Number(e.target.value) })
          }
        >
          {MAX_NAGS_CHOICES.map((count) => (
            <option key={count ?? NEVER} value={count ?? NEVER}>
              {count === null ? "Never" : count === 1 ? "1 nag" : `${count} nags`}
            </option>
          ))}
        </select>
      </label>

      <label className="row gap">
        <input
          type="checkbox"
          checked={edited.shake_enabled}
          onChange={(e) => choose({ shake_enabled: e.target.checked })}
        />
        Shake the display
      </label>
      <div className="setting-option">
        <label className="row gap">
          <input
            type="checkbox"
            checked={edited.pacer_enabled}
            onChange={(e) => choose({ pacer_enabled: e.target.checked })}
          />
          Play the pacer
        </label>
        <span className="muted setting-description">
          A few seconds of ticks at the target cadence, one per pedal turn. High ticks mean speed
          up, low ticks mean slow down.
          {muted && " Sound is off; turn it on in the Player to hear it."}
        </span>
      </div>
      {numberInput("pacer_volume_pct", "Pacer volume (%)")}
      <div className="row gap">
        {previewButton("too_slow", "Too slow")}
        {previewButton("too_fast", "Too fast")}
      </div>

      <button className="primary" onClick={() => void save()}>
        Save
      </button>
    </div>
  );
}
