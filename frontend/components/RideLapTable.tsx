import { type Ref, useEffect, useMemo, useRef, useState } from "react";
import type { WorkoutSegmentRow } from "../ipc";
import { type LapRow, lapTableRows } from "../lapTable";
import { useStore } from "../state";
import VoiceComposer from "./VoiceComposer";

/** The panel's open/closed choice sticks across rides, like the stats strip. */
const RAIL_COLLAPSED_KEY = "trainerpro.player.rail-collapsed";
const MISSING = "–";

function readCollapsed(): boolean {
  try {
    return localStorage.getItem(RAIL_COLLAPSED_KEY) === "1";
  } catch {
    return false;
  }
}

function value(n: number | null): string {
  return n === null ? MISSING : String(n);
}

function LapTableRow({ row, rowRef }: { row: LapRow; rowRef?: Ref<HTMLDivElement> }) {
  return (
    <div
      ref={rowRef}
      role="row"
      className={`lap-row lap-row-${row.state}${row.skipped ? " lap-row-skipped" : ""}`}
      aria-current={row.state === "current" ? "step" : undefined}
    >
      <span role="cell" className="lap-name">
        <span className="lap-zone" style={{ background: row.zoneColor }} aria-hidden="true" />
        <span className="lap-name-text">
          <span className="lap-name-line">
            <span className="lap-name-label">{row.name}</span>
            {row.skipped && <span className="lap-tag lap-tag-skipped">Skipped</span>}
            {row.attemptLabel && <span className="lap-tag">{row.attemptLabel}</span>}
          </span>
          <span className="lap-duration">{row.duration}</span>
        </span>
      </span>
      <span role="cell" className="lap-target">
        <span>{row.target}</span>
        {row.intensityLabel ? (
          <span className="lap-intensity">{row.intensityLabel}</span>
        ) : (
          row.targetCadence && <span className="lap-target-sub">{row.targetCadence}</span>
        )}
      </span>
      <span
        role="cell"
        className="lap-num lap-power"
        style={row.powerColor && !row.skipped ? { color: row.powerColor } : undefined}
      >
        {row.state === "upcoming" ? MISSING : value(row.averagePowerW)}
      </span>
      <span role="cell" className="lap-num">
        {row.state === "upcoming" ? MISSING : value(row.averageCadenceRpm)}
      </span>
      <span role="cell" className="lap-num">
        {row.state === "upcoming" ? MISSING : value(row.averageHeartRateBpm)}
      </span>
    </div>
  );
}

export default function RideLapTable({
  segments,
  ftpW,
}: {
  segments: WorkoutSegmentRow[];
  ftpW: number | null;
}) {
  const results = useStore((state) => state.rideTimeline.results);
  const player = useStore((state) => state.player);
  const voiceEnabled = useStore((state) => state.settings?.voice_enabled ?? false);
  const [collapsed, setCollapsed] = useState(readCollapsed);
  const bodyRef = useRef<HTMLDivElement>(null);
  const currentRef = useRef<HTMLDivElement>(null);
  const followRef = useRef(true);
  const [showCurrent, setShowCurrent] = useState(false);

  const rows = useMemo(
    () => lapTableRows({ segments, results, player, ftpW }),
    [segments, results, player, ftpW],
  );

  const toggleCollapsed = () => {
    setCollapsed((value) => {
      try {
        localStorage.setItem(RAIL_COLLAPSED_KEY, value ? "0" : "1");
      } catch {
        // A blocked store only costs the preference, not the toggle.
      }
      return !value;
    });
  };

  const scrollToCurrent = (behavior: ScrollBehavior = "smooth") => {
    currentRef.current?.scrollIntoView({ block: "nearest", behavior });
    followRef.current = true;
    setShowCurrent(false);
  };

  // Keep the interval being ridden in view unless the rider scrolled away.
  const currentIndex = player && player.phase !== "finished" ? player.seg_idx : null;
  useEffect(() => {
    if (collapsed) return;
    if (followRef.current) scrollToCurrent(results.length === 0 ? "auto" : "smooth");
  }, [currentIndex, results.length, collapsed]);

  const onScroll = () => {
    const body = bodyRef.current;
    const current = currentRef.current;
    if (!body || !current) return;
    const view = body.getBoundingClientRect();
    const row = current.getBoundingClientRect();
    const visible = row.bottom > view.top && row.top < view.bottom;
    followRef.current = visible;
    setShowCurrent(!visible);
  };

  const toggle = (
    <button
      type="button"
      className="ride-rail-toggle"
      onClick={toggleCollapsed}
      title={collapsed ? "Show the workout table" : "Hide the workout table"}
      aria-label={collapsed ? "Show the workout table" : "Hide the workout table"}
      aria-expanded={!collapsed}
    >
      {collapsed ? "›" : "‹"}
    </button>
  );

  if (collapsed) {
    return (
      <aside className="ride-event-rail ride-event-rail-collapsed" aria-label="Workout">
        {toggle}
      </aside>
    );
  }

  return (
    <aside className="ride-event-rail" aria-label="Workout">
      {toggle}
      <div className="lap-table" role="table" aria-label="Intervals">
        <div role="row" className="lap-row lap-head">
          <span role="columnheader">Interval</span>
          <span role="columnheader" className="lap-num">Target</span>
          <span role="columnheader" className="lap-num">W</span>
          <span role="columnheader" className="lap-num">rpm</span>
          <span role="columnheader" className="lap-num">bpm</span>
        </div>
        <div className="lap-body-wrap">
          <div ref={bodyRef} className="lap-body" role="rowgroup" onScroll={onScroll}>
            {rows.map((row) => (
              <LapTableRow
                key={row.key}
                row={row}
                rowRef={row.state === "current" ? currentRef : undefined}
              />
            ))}
          </div>
          {showCurrent && (
            <button className="lap-current-jump" onClick={() => scrollToCurrent()}>
              Current interval
            </button>
          )}
        </div>
      </div>
      {voiceEnabled && <VoiceComposer />}
    </aside>
  );
}
