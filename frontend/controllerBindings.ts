import type { ControllerButton, ControllerProfile } from "./ipc";

interface ControllerBinding {
  pauseResume: ControllerButton;
  help: string;
}

const bindings: Record<ControllerProfile, ControllerBinding> = {
  wahoo_virtual_bike: {
    pauseResume: "left_steer",
    help: "Left steering to pause or resume",
  },
  zwift_ride: {
    pauseResume: "a",
    help: "Press A to pause or resume",
  },
};

export function controllerBinding(profile: ControllerProfile | null): ControllerBinding | null {
  return profile ? bindings[profile] ?? null : null;
}
