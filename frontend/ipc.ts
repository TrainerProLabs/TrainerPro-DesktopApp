// Typed mirror of the backend command surface in backend/src/commands/.

import { invoke } from "@tauri-apps/api/core";

export type Role = "trainer" | "hrm" | "controller";
export type ControllerSource = "trainer_controls" | "paired_controller" | "disabled";
export type ControllerProfile = "wahoo_virtual_bike" | "zwift_ride";
export type ControllerButton = "left_steer" | "right_steer" | "left_up" | "left_down" | "right_up" | "right_down" | "left_shift_up" | "left_shift_down" | "right_shift_up" | "right_shift_down" | "left_brake" | "right_brake" | "dpad_up" | "dpad_down" | "dpad_left" | "dpad_right" | "a" | "b" | "y" | "z" | "left_power" | "right_power" | "left_on_off" | "right_on_off";
export interface ControllerInputEvent {
  generation: number;
  profile: ControllerProfile | null;
  event: { kind: "button"; button: ControllerButton; pressed: boolean } | { kind: "cancel" };
}

export interface WorkoutSummary {
  id: string;
  name: string;
  description: string;
  training_focus: string | null;
  duration_s: number;
  est_if: number;
  est_tss: number;
  graph: [number, number][]; // (t_s, %FTP) breakpoints
  origin: string | null;
}

export interface SchedulePlacement {
  date_local: string;
  time_local: string | null;
  time_zone: string | null;
}

export type NextUpItem =
  | {
      kind: "scheduled";
      scheduled_workout_id: string;
      placement: SchedulePlacement;
      workout: WorkoutSummary;
    }
  | {
      kind: "recommendation";
      recommender: string;
      training_focus: string;
      workout: WorkoutSummary;
    };

export interface ImportResult {
  summary: WorkoutSummary;
  warnings: string[];
}

export interface DeviceSlot {
  role: Role;
  saved_name: string | null;
  saved_platform_id: string | null;
  connected: boolean;
  controller_source: ControllerSource | null;
  controller_profile: ControllerProfile | null;
  error: string | null;
}

export interface ScanResult {
  platform_id: string;
  name: string;
  rssi: number | null;
  role: Role;
}

export interface PlayerState {
  phase: "ready" | "riding" | "paused" | "finished";
  workout_session_id: string;
  workout_definition_id: string;
  scheduled_workout_id: string | null;
  workout_name: string;
  workout_duration_s: number;
  seg_idx: number | null;
  seg_remaining_s: number;
  /** Position in the workout — a skip jumps this forward. */
  elapsed_s: number;
  /** Time actually ridden: pauses and skipped spans excluded. */
  ride_s: number;
  intensity: number;
  /** Resolved workout power prescription after FTP/intensity adjustment. */
  target_power_w: number | null;
  /** Compiled workout cadence prescription. */
  target_cadence_rpm: number | null;
  /** Averages over the current interval attempt so far; reset each interval. */
  seg_average_power_w: number | null;
  seg_average_cadence_rpm: number | null;
  seg_average_heart_rate_bpm: number | null;
  average_power_w: number | null;
  /** Live session totals, same maths as the post-ride summary. */
  normalized_power_w: number | null;
  training_stress_score: number | null;
  /** Efficiency factor: NP / average HR. Null without an HRM. */
  ef: number | null;
  kcal: number | null;
  erg_enabled: boolean;
}

export interface PlayerMeasurement {
  power_w: number | null;
  cadence_rpm: number | null;
  heart_rate_bpm: number | null;
  power_smoothed_3s_w: number | null;
}

/** One 1 Hz point of the ridden trace, the same sample the journal records.
    `elapsed_s` is the workout position, so a Go To makes it jump. */
export interface RideTracePoint {
  elapsed_s: number;
  power_w: number | null;
  cadence_rpm: number | null;
}

/** One nag, emitted as `cadence_nag` to every window when it is due. */
export interface CadenceNag {
  direction: "too_slow" | "too_fast";
  target_cadence_rpm: number;
  shake_enabled: boolean;
  /** Null when the pacer is off. */
  pacer_volume_pct: number | null;
}

/** Live outcome of a workout-segment attempt, including entirely skipped attempts. */
export interface WorkoutSegmentResult {
  workout_session_id: string;
  segment_index: number;
  /** 1-based: above 1 when a backward Go To re-rode this interval. */
  attempt: number;
  planned_duration_s: number;
  ridden_duration_s: number;
  average_power_w: number | null;
  average_cadence_rpm: number | null;
  average_heart_rate_bpm: number | null;
  skipped: boolean;
}

export interface ActivitySegmentRow {
  start_s: number;
  duration_s: number;
  average_power_w: number | null;
  max_power_w: number | null;
  average_heart_rate_bpm: number | null;
}

export interface ActivitySummary {
  activity_id: string;
  scheduled_workout_id: string | null;
  workout_name: string;
  started_at_unix_ms: number;
  elapsed_s: number;
  timer_s: number;
  average_power_w: number | null;
  max_power_w: number | null;
  normalized_power_w: number | null;
  intensity_factor: number | null;
  training_stress_score: number | null;
  average_heart_rate_bpm: number | null;
  max_heart_rate_bpm: number | null;
  work_kj: number;
  completed_pct: number;
  fit_path: string;
  activity_segments: ActivitySegmentRow[];
}

/** What was ridden, on the ride's own clock: pauses take no time, and skipped
    workout segments are absent. */
export interface ActivityRecording {
  /** FTP the ride was executed against. */
  ftp_w: number;
  average_cadence_rpm: number | null;
  segments: RecordedSegment[];
  samples: RecordedSample[];
}

export interface RecordedSegment {
  timer_start_s: number;
  timer_duration_s: number;
}

export interface RecordedSample {
  timer_s: number;
  power_w: number | null;
  /** Prescribed power. Null where nothing was prescribed. */
  target_power_w: number | null;
  heart_rate_bpm: number | null;
}

export interface ActivityRow {
  id: string;
  scheduled_workout_id: string | null;
  workout_name: string;
  started_at_unix_ms: number;
  timer_s: number;
  average_power_w: number | null;
  normalized_power_w: number | null;
  training_stress_score: number | null;
  average_heart_rate_bpm: number | null;
  completed_pct: number;
  fit_path: string;
}

export interface Profile {
  name: string;
  ftp: number;
  weight_kg: number;
}

/** One workout-library provider's persisted state (Rust SourceConfig). */
export interface SourceConfig {
  enabled: boolean;
  values: Record<string, string>;
}

/** When and how the rider is nagged about cadence (Rust CadenceNagSettings).
    The backend clamps every number to its supported range. */
export interface CadenceNagSettings {
  enabled: boolean;
  /** Which pair of limits applies; the other pair is kept for switching back. */
  limit_unit: "rpm" | "percent";
  below_target_rpm: number;
  above_target_rpm: number;
  below_target_pct: number;
  above_target_pct: number;
  first_nag_delay_s: number;
  repeat_interval_s: number;
  /** Nags before giving up until the rider recovers; null never gives up. */
  max_nags: number | null;
  shake_enabled: boolean;
  pacer_enabled: boolean;
  pacer_volume_pct: number;
}

export interface Settings {
  profile: Profile;
  record_distance: boolean;
  intensity_default: number;
  export_dir: string | null;
  /** Workout-library providers keyed by id (woz, …). */
  sources: Record<string, SourceConfig>;
  cadence_nag: CadenceNagSettings;
}

export type ProviderCapability = "planning" | "activities";

export interface ProviderDefinition {
  id: string;
  name: string;
  description: string;
  notice: string | null;
  manual_import_url: string | null;
  capabilities: ProviderCapability[];
}

export interface ActivityUpload {
  connection_id: string;
  activity_id: string;
  remote_activity_id: string;
  uploaded_at_unix_ms: number;
}

export interface ProviderConnection {
  provider: ProviderDefinition;
  connection_id: string | null;
  state: "disconnected" | "connected" | "needs_sign_in" | "unavailable";
  external_account_id: string | null;
  display_name: string | null;
  error: AppError | null;
  plan_source: {
    time_zone: string | null;
    last_sync_succeeded_at_unix_ms: number | null;
    last_sync_error: string | null;
  } | null;
  activity_destination: { uploads: ActivityUpload[] } | null;
}

export type GarminSignInResult = { status: "connected" | "cancelled" };
export type HarnessSignInResult = { status: "connected" | "cancelled" };

export interface PlanSyncReport {
  inserted: number;
  updated: number;
  unchanged: number;
  removed: number;
  unsupported: number;
  issues: string[];
  oldest_date_local: string;
  newest_date_local: string;
}

/** Where a segment sits inside its innermost repeat block. */
export interface SegmentRepeat {
  /** Identifies the block; segments of one block share it. */
  block_index: number;
  /** Counts from 1. */
  rep_number: number;
  rep_count: number;
}

export interface WorkoutSegmentRow {
  kind: "steady" | "ramp" | "freeride";
  label: string;
  note: string | null;
  duration_s: number;
  start_pct: number;
  end_pct: number;
  cadence_rpm: number | null;
  /** Null outside a repeat; absent in rows cached before repeats were tracked. */
  repeat?: SegmentRepeat | null;
}

export interface WorkoutDetail {
  summary: WorkoutSummary;
  segments: WorkoutSegmentRow[];
  /** The builder's view of this definition when it can be edited in place. */
  editable_draft: WorkoutDraft | null;
  /** Why `editable_draft` is null, phrased for the Edit control. */
  edit_blocker: string | null;
}

/** Immutable workout profile captured when this player session was loaded. */
export interface PlayerWorkoutProfile {
  workout_session_id: string;
  graph: [number, number][];
  segments: WorkoutSegmentRow[];
  ftp_w: number;
}

export interface WozCollection {
  slug: string;
  title: string;
}

export interface WozWorkout {
  workout_ref: string;
  title: string;
  duration_s: number;
  est_if: number;
  est_tss: number;
  graph: [number, number][];
  segments: WorkoutSegmentRow[];
}


export interface DeviceMeasurement {
  role: Role;
  power_w?: number | null;
  cadence_rpm?: number | null;
  heart_rate_bpm?: number | null;
}

export interface DeviceStatusEvent {
  role: Role;
  status: "disconnected" | "connecting" | "connected" | "reconnecting";
  name: string | null;
}

export interface AppError {
  code: string;
  message: string;
}

/** Authoring tree sent to `create_workout`. Mirrors tp_core::build::BuildNode
    (serde tags on `kind`); intensities are percent of FTP. */
export type DraftNode =
  | { kind: "simple"; duration_s: number; power_pct: number; cadence_rpm: number | null }
  | {
      kind: "ramp";
      duration_s: number;
      start_pct: number;
      end_pct: number;
      cadence_rpm: number | null;
    }
  | { kind: "repeat"; count: number; children: DraftNode[] };

export interface WorkoutDraft {
  name: string;
  description: string;
  nodes: DraftNode[];
}

export const ipc = {
  importWorkout: (path: string) => invoke<ImportResult>("import_workout", { path }),
  createWorkout: (draft: WorkoutDraft) => invoke<ImportResult>("create_workout", { draft }),
  /** Replace a Library-owned workout in place; the ID is unchanged. */
  updateWorkout: (id: string, draft: WorkoutDraft) =>
    invoke<ImportResult>("update_workout", { id, draft }),
  listWorkouts: () => invoke<WorkoutSummary[]>("list_workouts"),
  deleteWorkout: (id: string) => invoke<void>("delete_workout", { id }),
  getWorkoutDetail: (id: string) => invoke<WorkoutDetail>("get_workout_detail", { id }),
  listNextUp: () => invoke<NextUpItem[]>("list_next_up"),

  startScan: () => invoke<void>("start_scan"),
  connectDevice: (role: Role, platformId: string, name?: string) =>
    invoke<void>("connect_device", { role, platformId, name }),
  disconnectDevice: (role: Role) => invoke<void>("disconnect_device", { role }),
  forgetDevice: (role: Role) => invoke<void>("forget_device", { role }),
  setControllerSource: (source: Exclude<ControllerSource, "paired_controller">) => invoke<void>("set_controller_source", { source }),
  getDeviceState: () => invoke<DeviceSlot[]>("get_device_state"),

  loadWorkout: (id: string, scheduledWorkoutId: string | null = null) =>
    invoke<PlayerState>("load_workout", { id, scheduledWorkoutId }),
  startRide: () => invoke<void>("start_ride"),
  pauseRide: () => invoke<void>("pause_ride"),
  resumeRide: () => invoke<void>("resume_ride"),
  skipSegment: () => invoke<void>("skip_segment"),
  goToSegment: (index: number) => invoke<void>("go_to_segment", { index }),
  getRideTrace: () => invoke<RideTracePoint[]>("get_ride_trace"),
  setIntensity: (pct: number) => invoke<void>("set_intensity", { pct }),
  setErg: (enabled: boolean) => invoke<void>("set_erg", { enabled }),
  endRide: () => invoke<ActivitySummary>("end_ride"),
  clearRide: () => invoke<void>("clear_ride"),
  getPlayerState: () => invoke<PlayerState | null>("get_player_state"),
  /** On macOS, switch between the Player and the app beneath the HUD. */
  switchPlayerView: (workoutSessionId: string) =>
    invoke<void>("switch_player_view", { workoutSessionId }),
  /** Show the mini HUD window and hide the main window. */
  openMiniHud: () => invoke<void>("open_mini_hud"),
  /** Close the mini HUD window and bring the main window back. */
  closeMiniHud: () => invoke<void>("close_mini_hud"),
  /** Hide the mini HUD too; the Dock icon brings TrainerPro back. */
  hideMiniHud: () => invoke<void>("hide_mini_hud"),
  /** Size the HUD window for the control bar and caption below the strip. */
  setMiniHudLayout: (layout: { controlBarVisible: boolean; captionVisible: boolean }) =>
    invoke<void>("set_mini_hud_layout", layout),
  /** Shake the HUD window in place; dragging it cancels the shake. */
  shakeMiniHud: () => invoke<void>("shake_mini_hud"),
  getPlayerWorkoutProfile: (workoutSessionId: string) =>
    invoke<PlayerWorkoutProfile | null>("get_player_workout_profile", { workoutSessionId }),

  listProviderConnections: () => invoke<ProviderConnection[]>("list_provider_connections"),
  refreshProviderPlans: (connectionId: string) =>
    invoke<PlanSyncReport>("refresh_provider_plans", { connectionId }),
  disconnectProvider: (connectionId: string) => invoke<void>("disconnect_provider", { connectionId }),
  uploadActivity: (connectionId: string, activityId: string) =>
    invoke<ActivityUpload>("upload_activity", { connectionId, activityId }),
  openActivityImport: (providerId: string) => invoke<void>("open_activity_import", { providerId }),
  connectGarmin: (attemptId: string) => invoke<GarminSignInResult>("connect_garmin", { attemptId }),
  cancelGarminSignIn: (attemptId: string) => invoke<void>("cancel_garmin_sign_in", { attemptId }),
  connectHarness: (attemptId: string) => invoke<HarnessSignInResult>("connect_harness", { attemptId }),
  cancelHarnessSignIn: (attemptId: string) => invoke<void>("cancel_harness_sign_in", { attemptId }),
  listActivities: () => invoke<ActivityRow[]>("list_activities"),
  deleteActivity: (id: string) => invoke<void>("delete_activity", { id }),
  saveFitAs: (id: string, destPath: string) => invoke<void>("save_fit_as", { id, destPath }),
  revealFit: (id: string) => invoke<void>("reveal_fit", { id }),
  getActivityRecording: (id: string) => invoke<ActivityRecording>("get_activity_recording", { id }),
  saveRideImage: (destPath: string, pngBase64: string) =>
    invoke<void>("save_ride_image", { destPath, pngBase64 }),

  wozCollections: (force = false) => invoke<WozCollection[]>("woz_collections", { force }),
  wozWorkouts: (collection: string, force = false) =>
    invoke<WozWorkout[]>("woz_workouts", { collection, force }),
  wozRide: (collection: string, workoutRef: string) =>
    invoke<PlayerState>("woz_ride", { collection, workoutRef }),
  wozOpenPage: (collection: string) => invoke<void>("woz_open_page", { collection }),

  getSettings: () => invoke<Settings>("get_settings"),
  updateSettings: (settings: Settings) => invoke<Settings>("update_settings", { settings }),


  traceFrontend: (message: string) => invoke<void>("trace_frontend", { message }),
};

export function fmtDuration(totalS: number): string {
  const h = Math.floor(totalS / 3600);
  const m = Math.floor((totalS % 3600) / 60);
  const s = Math.floor(totalS % 60);
  const mm = h > 0 ? String(m).padStart(2, "0") : String(m);
  return (h > 0 ? `${h}:` : "") + `${mm}:${String(s).padStart(2, "0")}`;
}

export const isMac = navigator.platform.toUpperCase().includes("MAC");

/** Platform-appropriate label for revealing a file in the OS file manager. */
export const revealLabel = isMac ? "Reveal in Finder" : "Show in Explorer";
