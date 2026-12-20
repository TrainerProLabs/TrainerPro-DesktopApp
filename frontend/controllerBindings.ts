import { isMac, type ControllerButton, type ControllerProfile } from "./ipc";

interface ControllerBinding {
  pauseResume: ControllerButton;
  switchView: ControllerButton | null;
  help: string;
}

const bindings: Record<ControllerProfile, ControllerBinding> = {
  wahoo_virtual_bike: {
    pauseResume: "left_steer",
    switchView: isMac ? "right_steer" : null,
    help: isMac
      ? "Left steering to pause or resume · Right steering to switch between Player and HUD"
      : "Left steering to pause or resume",
  },
  zwift_ride: {
    pauseResume: "a",
    switchView: isMac ? "b" : null,
    help: isMac
      ? "Press A to pause or resume · B to switch between Player and HUD"
      : "Press A to pause or resume",
  },
};

export function controllerBinding(profile: ControllerProfile | null): ControllerBinding | null {
  return profile ? bindings[profile] ?? null : null;
}
