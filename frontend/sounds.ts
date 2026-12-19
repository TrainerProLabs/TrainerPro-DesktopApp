// Player audio feedback. Workout interval cues use the two clips inherited
// from WorkoutPlanner (public/countdown.wav and public/end.wav). The cadence
// pacer is synthesized, since its tempo follows the target.

import type { CadenceNag } from "./ipc";

/**
 * How far ahead of a segment boundary the countdown clip starts. The clip is
 * three low beeps at 0, 1 and 2 s and a high "go" beep at 3 s (ringing until
 * 3.5 s), so this is the offset of the go beep, not the clip length: the go
 * beep must land on the boundary itself.
 */
export const COUNTDOWN_LEAD_S = 3;

/** How long a nag's pacer ticks. The nagger's quiet end of an interval
    (`CADENCE_NAG_QUIET_END_MS` in `tp-core`) is this plus the countdown. */
export const PACER_DURATION_S = 4;
/** Room for the audio clock to start before the first tick is due. */
const PACER_LEAD_IN_S = 0.05;
/** Ticks sit higher to urge the rider on and lower to hold them back. */
const PACER_PITCH = { too_slow: 1.2, too_fast: 0.8 } as const;
/** A tick: a bright click over a softer body, each a falling sweep. */
const PACER_TICK_VOICES = [
  { type: "triangle", fromHz: 1650, toHz: 1250, lengthS: 0.06, gain: 0.42 },
  { type: "sine", fromHz: 620, toHz: 480, lengthS: 0.05, gain: 0.26 },
] as const;
const PACER_TICK_ATTACK_S = 0.004;
/** Exponential ramps cannot reach zero; this is inaudible. */
const PACER_SILENT_GAIN = 0.0001;
/** Loudness grows faster than gain, so low volumes keep useful steps. At full
    volume the two voices together peak just under full scale. */
const PACER_VOLUME_CURVE = 1.5;
const PACER_FULL_GAIN = 1.4;
const SECONDS_PER_MINUTE = 60;
const PERCENT_SCALE = 100;

const MUTE_KEY = "trainerpro.sounds.muted";

let muted = localStorage.getItem(MUTE_KEY) === "1";
let countdown: HTMLAudioElement | null = null;
let end: HTMLAudioElement | null = null;
let primed = false;

function clips(): HTMLAudioElement[] {
  if (!countdown) {
    countdown = new Audio("/countdown.wav");
    countdown.preload = "auto";
    end = new Audio("/end.wav");
    end.preload = "auto";
  }
  return [countdown, end!];
}

/**
 * WKWebView only allows playback that descends from a user gesture, and the
 * cues fire from a timer — so each element must be play()ed once inside a real
 * gesture to unlock it for the rest of the session.
 *
 * MUST be called only from a ride-start gesture (Start/Resume), never from a
 * global listener: an earlier version primed on the first click anywhere in the
 * app, which played a 3.5 s countdown at someone browsing the Library.
 *
 * Silence here is structural, not best-effort. `pause()` runs in the SAME TICK
 * as `play()`, so playback is cancelled before a frame of audio is emitted —
 * the previous version paused inside `.then()`, which only fires once playback
 * has already begun, and `muted` set moments earlier is not reliably applied to
 * a not-yet-loaded element. volume/muted are belt-and-braces on top.
 */
export function primeSounds() {
  if (primed) return;
  primed = true;
  for (const a of clips()) {
    a.muted = true;
    a.volume = 0;
    const p = a.play();
    a.pause();
    a.currentTime = 0;
    // play() rejects with AbortError because we paused it — that is the
    // intended path, and the element is unlocked either way.
    void Promise.resolve(p)
      .catch(() => {})
      .then(() => {
        a.pause();
        a.currentTime = 0;
        a.muted = false;
        a.volume = 1;
      });
  }
}

function play(a: HTMLAudioElement) {
  if (muted) return;
  a.currentTime = 0;
  void a.play().catch(() => {
    /* blocked or no output device — a missing cue must never break the ride */
  });
}

export function playCountdown() {
  play(clips()[0]);
}

export function playEnd() {
  play(clips()[1]);
}

export function isMuted() {
  return muted;
}

export function setMuted(next: boolean) {
  muted = next;
  localStorage.setItem(MUTE_KEY, next ? "1" : "0");
  if (next) {
    for (const a of clips()) a.pause();
    stopPacer();
  }
}

/** When each tick falls, in seconds from the first: one per pedal turn. */
export function pacerTickTimesS(targetCadenceRpm: number): number[] {
  const tickCount = Math.max(
    1,
    Math.floor((PACER_DURATION_S * targetCadenceRpm) / SECONDS_PER_MINUTE),
  );
  return Array.from(
    { length: tickCount },
    (_, turn) => (turn * SECONDS_PER_MINUTE) / targetCadenceRpm,
  );
}

let pacerAudio: AudioContext | null = null;
/** Everything the current pacer plays goes through this; cutting it off
    silences ticks already scheduled. */
let pacerOutput: GainNode | null = null;

function silencePacer(): void {
  pacerOutput?.disconnect();
  pacerOutput = null;
}

/** Let go of the audio device between pacers: a context left running keeps
    the computer awake long after the ride. */
function releasePacerAudio(): void {
  void pacerAudio?.suspend().catch(() => undefined);
}

/**
 * Create and unlock the pacer's audio. Like `primeSounds`, call it from a user
 * gesture; unlike it, this makes no sound, so any gesture that makes a nag
 * possible will do.
 */
export function primePacer(): void {
  if (pacerAudio) return;
  pacerAudio = new AudioContext();
  const audio = pacerAudio;
  void audio.resume()
    .then(() => {
      if (pacerOutput === null) releasePacerAudio();
    })
    .catch(() => undefined);
}

function schedulePacerTick(
  audio: AudioContext,
  output: GainNode,
  atS: number,
  pitch: number,
): OscillatorNode[] {
  return PACER_TICK_VOICES.map((voice) => {
    const oscillator = audio.createOscillator();
    const envelope = audio.createGain();
    oscillator.type = voice.type;
    oscillator.frequency.setValueAtTime(voice.fromHz * pitch, atS);
    oscillator.frequency.exponentialRampToValueAtTime(voice.toHz * pitch, atS + voice.lengthS);
    envelope.gain.setValueAtTime(PACER_SILENT_GAIN, atS);
    envelope.gain.exponentialRampToValueAtTime(voice.gain, atS + PACER_TICK_ATTACK_S);
    envelope.gain.exponentialRampToValueAtTime(PACER_SILENT_GAIN, atS + voice.lengthS);
    oscillator.connect(envelope);
    envelope.connect(output);
    oscillator.start(atS);
    oscillator.stop(atS + voice.lengthS);
    return oscillator;
  });
}

/**
 * Tick the target cadence for a few seconds so the rider can pedal to it.
 * Every tick is scheduled ahead on the audio clock: the main window is hidden
 * behind the mini HUD, where timers may be throttled.
 */
export function playPacer(
  direction: CadenceNag["direction"],
  targetCadenceRpm: number,
  volumePct: number,
): void {
  if (muted) return;
  silencePacer();
  primePacer();
  const audio = pacerAudio!;
  const output = audio.createGain();
  output.gain.value = (volumePct / PERCENT_SCALE) ** PACER_VOLUME_CURVE * PACER_FULL_GAIN;
  output.connect(audio.destination);
  pacerOutput = output;
  void audio.resume()
    .then(() => {
      if (pacerOutput !== output) return; // stopped or replaced meanwhile
      const firstTickS = audio.currentTime + PACER_LEAD_IN_S;
      const voices = pacerTickTimesS(targetCadenceRpm).flatMap((tickS) =>
        schedulePacerTick(audio, output, firstTickS + tickS, PACER_PITCH[direction]),
      );
      // The first voice of a tick is the longer one, so it ends the pacer.
      voices[voices.length - PACER_TICK_VOICES.length].onended = () => {
        if (pacerOutput === output) stopPacer();
      };
    })
    .catch(() => {
      /* no output device — a missing cue must never break the ride */
    });
}

/** Silence the pacer, including ticks already scheduled. */
export function stopPacer(): void {
  if (pacerOutput === null) return;
  silencePacer();
  releasePacerAudio();
}
