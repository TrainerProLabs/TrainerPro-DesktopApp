import { controllerBinding } from "./controllerBindings";
import type { ControllerButton, ControllerInputEvent } from "./ipc";

/** Only a fresh press can act. A held button stays blocked
    across cancellation or reconnect until the current source reports it up. */
export function createControllerInputHandler(pauseResume: () => void, switchView?: () => void) {
  let generation: number | undefined;
  const held = new Set<ControllerButton>();
  return (input: ControllerInputEvent, visible: boolean) => {
    if (generation !== undefined && input.generation < generation) return;
    generation = input.generation;
    if (input.event.kind === "cancel") return;
    const { button, pressed } = input.event;
    const binding = controllerBinding(input.profile);
    if (!binding || (button !== binding.pauseResume && button !== binding.switchView)) return;
    if (!pressed) {
      held.delete(button);
    } else if (!held.has(button)) {
      held.add(button);
      if (button === binding.switchView) switchView?.();
      else if (visible) pauseResume();
    }
  };
}
