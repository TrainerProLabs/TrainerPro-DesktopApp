import type { ControllerButton, ControllerInputEvent } from "./ipc";
import { controllerBinding } from "./controllerBindings";

interface ControllerActions {
  pauseResume: () => void;
  visible: () => boolean;
}

/** Owns button continuity: one action per press, and a press interrupted by a
    cancel or a new generation must be released before it can act again. */
export function createControllerInputHandler(actions: ControllerActions) {
  let generation = -1;
  const held = new Set<ControllerButton>();
  const blocked = new Set<ControllerButton>();
  return (input: ControllerInputEvent) => {
    if (input.generation < generation) return;
    if (input.generation !== generation || input.event.kind === "cancel") {
      for (const button of held) blocked.add(button);
      held.clear();
      generation = input.generation;
    }
    if (input.event.kind === "cancel") return;
    const binding = controllerBinding(input.profile);
    if (!binding) return;
    const { button, pressed } = input.event;
    if (!pressed) {
      blocked.delete(button);
      held.delete(button);
      return;
    }
    if (blocked.has(button) || held.has(button)) return;
    held.add(button);
    if (button === binding.pauseResume && actions.visible()) actions.pauseResume();
  };
}
