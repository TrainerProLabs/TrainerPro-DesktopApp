import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { createControllerInputHandler } from "../controllerInput";
import { type AppError, type ControllerInputEvent, ipc } from "../ipc";
import { useStore } from "../state";

const INTENSITY_PERCENT_MIN = 50;
const INTENSITY_PERCENT_MAX = 150;
const PERCENT_SCALE = 100;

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

export const playerActions = {
  startRide: () => runPlayerAction(ipc.startRide),
  pauseRide: () => runPlayerAction(ipc.pauseRide),
  resumeRide: () => runPlayerAction(ipc.resumeRide),
  skipSegment: () => runPlayerAction(ipc.skipSegment),
  goToSegment: (index: number) => runPlayerAction(() => ipc.goToSegment(index)),
  setIntensity: (intensity: number) => runPlayerAction(() => ipc.setIntensity(boundedIntensity(intensity))),
  setErg: (enabled: boolean) => runPlayerAction(() => ipc.setErg(enabled)),
  /** Switch the cadence nagger, mid-ride included; the choice is saved. */
  setCadenceNagEnabled: (enabled: boolean) => runPlayerAction(() => saveCadenceNagEnabled(enabled)),
};

/** Both windows receive presses. Pause belongs to the visible one. Only the
    Player stays mounted through a switch, so it tracks the switch button's
    press and release even when the HUD opens or closes between them. */
export function useControllerActions(view: "player" | "hud", settle: (action: Promise<void>) => void) {
  useEffect(() => {
    let disposed = false;
    function pauseResume() {
      const phase = useStore.getState().player?.phase;
      if (phase === "riding") settle(playerActions.pauseRide());
      else if (phase === "paused") settle(playerActions.resumeRide());
    }
    function switchView() {
      const player = useStore.getState().player;
      if (player?.phase === "riding" || player?.phase === "paused") {
        settle(runPlayerAction(() => ipc.switchPlayerView(player.workout_session_id)));
      }
    }
    const input = createControllerInputHandler(pauseResume, view === "player" ? switchView : undefined);
    const subscription = listen<ControllerInputEvent>("controller_input", ({ payload }) => {
      if (!disposed) input(payload, document.visibilityState === "visible");
    });
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten());
    };
  }, [view, settle]);
}
