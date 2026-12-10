import { ipc } from "../../ipc";
import BrowserSignIn from "./BrowserSignIn";
import type { SignInProps } from "./index";

// Called as a function so the shared form's hooks belong to this component.
export default function GarminSignIn(props: SignInProps) {
  return BrowserSignIn({
    ...props,
    providerName: "Garmin",
    intro: "Sign in on Garmin’s website in a separate window. TrainerPro stores session tokens in your system credential manager.",
    waiting: "Complete sign-in in the Garmin window.",
    connect: (attemptId) => ipc.connectGarmin(attemptId),
    cancel: (attemptId) => ipc.cancelGarminSignIn(attemptId),
  });
}
