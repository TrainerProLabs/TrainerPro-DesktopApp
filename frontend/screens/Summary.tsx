import { useEffect, useState } from "react";
import ActivityDestinations from "../components/ActivityDestinations";
import { save } from "@tauri-apps/plugin-dialog";
import { AppError, fmtDuration, ipc } from "../ipc";
import { renderRideImage } from "../rideImageCanvas";
import { useStore } from "../state";

export default function Summary() {
  const { summary, go, pushToast } = useStore();
  const [savingImage, setSavingImage] = useState(false);

  useEffect(() => {
    void useStore.getState().refreshProviderConnections().catch((error) =>
      pushToast("error", error.message ?? String(error)));
  }, [pushToast]);

  if (!summary) {
    return (
      <div className="screen">
        <p className="empty">No activity summary.</p>
        <button onClick={() => go("activities")}>Activities</button>
      </div>
    );
  }

  function exportName(extension: string) {
    const date = new Date(summary!.started_at_unix_ms).toISOString().slice(0, 10);
    return `TrainerPro_${summary!.workout_name.replace(/\W+/g, "_")}_${date}.${extension}`;
  }

  async function saveImage() {
    setSavingImage(true);
    try {
      const dest = await save({
        defaultPath: exportName("png"),
        filters: [{ name: "PNG image", extensions: ["png"] }],
      });
      if (!dest) return;
      const recording = await ipc.getActivityRecording(summary!.activity_id);
      await ipc.saveRideImage(dest, await renderRideImage(summary!, recording));
      pushToast("info", "Image saved");
    } catch (error) {
      pushToast("error", (error as AppError).message ?? String(error));
    } finally {
      setSavingImage(false);
    }
  }

  async function saveFit() {
    const dest = await save({
      defaultPath: exportName("fit"),
      filters: [{ name: "FIT activity", extensions: ["fit"] }],
    });
    if (!dest) return;
    await ipc.saveFitAs(summary!.activity_id, dest);
    pushToast("info", "FIT file saved");
  }

  const stat = (label: string, value: string) => (
    <div className="stat">
      <span className="stat-value">{value}</span>
      <span className="stat-label">{label}</span>
    </div>
  );

  return (
    <div className="screen">
      <header className="screen-head">
        <h1>{summary.workout_name}</h1>
        <span className="muted">
          {new Date(summary.started_at_unix_ms).toLocaleString()} ·{" "}
          {Math.round(summary.completed_pct)}% completed
        </span>
      </header>

      <div className="stat-row">
        {stat("moving time", fmtDuration(summary.timer_s))}
        {stat(
          "avg power",
          summary.average_power_w != null ? `${summary.average_power_w} W` : "–",
        )}
        {stat(
          "NP",
          summary.normalized_power_w != null ? `${summary.normalized_power_w} W` : "–",
        )}
        {stat(
          "IF",
          summary.intensity_factor != null ? summary.intensity_factor.toFixed(2) : "–",
        )}
        {stat(
          "TSS",
          summary.training_stress_score != null
            ? String(Math.round(summary.training_stress_score))
            : "–",
        )}
        {stat(
          "avg HR",
          summary.average_heart_rate_bpm != null
            ? `${summary.average_heart_rate_bpm}`
            : "–",
        )}
        {stat("work", `${summary.work_kj} kJ`)}
      </div>

      <h2>Activity segments</h2>
      <table className="table">
        <thead>
          <tr>
            <th>#</th>
            <th>start</th>
            <th>duration</th>
            <th>avg W</th>
            <th>max W</th>
            <th>avg HR</th>
          </tr>
        </thead>
        <tbody>
          {summary.activity_segments.map((segment, i) => (
            <tr key={i}>
              <td>{i + 1}</td>
              <td>{fmtDuration(segment.start_s)}</td>
              <td>{fmtDuration(segment.duration_s)}</td>
              <td>{segment.average_power_w ?? "–"}</td>
              <td>{segment.max_power_w ?? "–"}</td>
              <td>{segment.average_heart_rate_bpm ?? "–"}</td>
            </tr>
          ))}
        </tbody>
      </table>

      <div className="row gap export-row">
        <button className="primary" onClick={saveFit}>
          Save .FIT…
        </button>
        <button disabled={savingImage} onClick={() => void saveImage()}>
          {savingImage ? "Generating image…" : "Generate social media image…"}
        </button>
        <ActivityDestinations activityId={summary.activity_id} />
        <button className="ghost" onClick={() => go("library")}>
          Done
        </button>
      </div>
    </div>
  );
}
