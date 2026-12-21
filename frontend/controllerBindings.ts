import { isMac, type ControllerButton, type ControllerProfile } from "./ipc";

interface ControllerBinding {
  pauseResume: ControllerButton;
  switchView: ControllerButton | null;
  help: string;
}

const bindings: Record<ControllerProfile, ControllerBinding> = {
  wahoo_virtual_bike: {
    pauseResume: isMac ? "right_down" : "left_steer",
    switchView: isMac ? "right_up" : null,
    help: isMac
      ? "Right top front to switch between Player and HUD · Right top rear to pause or resume"
      : "Left steering to pause or resume",
  },
  zwift_ride: {
    pauseResume: isMac ? "b" : "a",
    switchView: isMac ? "y" : null,
    help: isMac
      ? "Y (top) to switch between Player and HUD · B (bottom) to pause or resume"
      : "Press A to pause or resume",
  },
};

export function controllerBinding(profile: ControllerProfile | null): ControllerBinding | null {
  return profile ? bindings[profile] ?? null : null;
}
