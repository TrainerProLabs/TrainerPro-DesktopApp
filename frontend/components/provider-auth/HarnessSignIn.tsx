import { ipc } from "../../ipc";
import BrowserSignIn from "./BrowserSignIn";
import type { SignInProps } from "./index";

// Called as a function so the shared form's hooks belong to this component.
export default function HarnessSignIn(props: SignInProps) {
  return BrowserSignIn({
    ...props,
    providerName: "Harness",
    intro: "Sign in to Harness in your browser, then return here. TrainerPro stores access tokens in your system credential manager.",
    waiting: "Complete sign-in in your browser.",
    connect: (attemptId) => ipc.connectHarness(attemptId),
    cancel: (attemptId) => ipc.cancelHarnessSignIn(attemptId),
  });
}
