import { type AppError, ipc } from "../ipc";
import { useStore } from "../state";

export interface PlayerActionCommands {
  startRide: () => Promise<void>;
  pauseRide: () => Promise<void>;
  resumeRide: () => Promise<void>;
  skipSegment: () => Promise<void>;
  /** Jump to the start of interval `index`. */
  goToSegment: (index: number) => Promise<void>;
  setIntensity: (intensity: number) => Promise<void>;
  setErg: (enabled: boolean) => Promise<void>;
  /** Switch the cadence nagger, mid-ride included; the choice is saved. */
  setCadenceNagEnabled: (enabled: boolean) => Promise<void>;
}

export const INTENSITY_PERCENT_MIN = 50;
export const INTENSITY_PERCENT_MAX = 150;
export const PERCENT_SCALE = 100;

function errorMessage(error: unknown): string {
  return (error as AppError)?.message ?? (error instanceof Error ? error.message : String(error));
}

/** A failed command toasts; success shows in the Player's own controls. */
async function runPlayerAction(execute: () => Promise<void>): Promise<void> {
  try {
    await execute();
  } catch (error) {
    useStore.getState().pushToast("error", `Command failed: ${errorMessage(error)}`);
    throw error;
  }
}

/** The store changes first so the Player reacts at once, and goes back to what
    the backend has if saving fails. */
async function saveCadenceNagEnabled(enabled: boolean): Promise<void> {
  const { settings, refreshSettings } = useStore.getState();
  if (!settings) return;
  const next = { ...settings, cadence_nag: { ...settings.cadence_nag, enabled } };
  useStore.setState({ settings: next });
  try {
    await ipc.updateSettings(next);
  } catch (error) {
    await refreshSettings().catch(() => undefined);
    throw error;
  }
}

function boundedIntensity(intensity: number): number {
  return Math.min(
    INTENSITY_PERCENT_MAX / PERCENT_SCALE,
    Math.max(INTENSITY_PERCENT_MIN / PERCENT_SCALE, intensity),
  );
}

export const playerActions: PlayerActionCommands = {
  startRide: () => runPlayerAction(ipc.startRide),
  pauseRide: () => runPlayerAction(ipc.pauseRide),
  resumeRide: () => runPlayerAction(ipc.resumeRide),
  skipSegment: () => runPlayerAction(ipc.skipSegment),
  goToSegment: (index) => runPlayerAction(() => ipc.goToSegment(index)),
  setIntensity: (intensity) => runPlayerAction(() => ipc.setIntensity(boundedIntensity(intensity))),
  setErg: (enabled) => runPlayerAction(() => ipc.setErg(enabled)),
  setCadenceNagEnabled: (enabled) => runPlayerAction(() => saveCadenceNagEnabled(enabled)),
};
