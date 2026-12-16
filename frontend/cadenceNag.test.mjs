import assert from "node:assert/strict";
import { build } from "esbuild";
import { before, beforeEach, test } from "node:test";

// The controller and the real sound module, over a stand-in audio clock.
let cadence, sounds;
let audio; // the latest FakeAudioContext

class FakeParam {
  value = 1;
  points = [];
  setValueAtTime(value, at) { this.points.push({ value, at }); }
  exponentialRampToValueAtTime(value, at) { this.points.push({ value, at }); }
}
class FakeNode {
  outputs = new Set();
  connect(node) { this.outputs.add(node); }
  disconnect() { this.outputs.clear(); }
}
class FakeAudioContext {
  currentTime = 100;
  state = "suspended";
  destination = new FakeNode();
  oscillators = [];
  constructor() { audio = this; }
  async resume() { this.state = "running"; }
  async suspend() { this.state = "suspended"; }
  createGain() { return Object.assign(new FakeNode(), { gain: new FakeParam() }); }
  createOscillator() {
    const oscillator = Object.assign(new FakeNode(), {
      frequency: new FakeParam(),
      start(at) { this.startsAt = at; },
      stop(at) { this.stopsAt = at; },
    });
    this.oscillators.push(oscillator);
    return oscillator;
  }
  reaches(node) {
    return node === this.destination || [...node.outputs].some((next) => this.reaches(next));
  }
  /** Start times, from now, of the ticks the rider will hear. */
  audibleTicks() {
    const starts = this.oscillators.filter((o) => this.reaches(o)).map((o) => o.startsAt);
    return [...new Set(starts)].sort((a, b) => a - b).map((at) => at - this.currentTime);
  }
  /** Play everything out to the end. */
  async finish() {
    const last = this.oscillators.reduce((a, b) => (b.stopsAt >= a.stopsAt ? b : a));
    for (const oscillator of this.oscillators) oscillator.onended?.();
    this.currentTime = last.stopsAt;
    await settled();
  }
}

const settled = () => new Promise((resolve) => setImmediate(resolve));

before(async () => {
  const stored = new Map();
  globalThis.localStorage = {
    getItem: (key) => stored.get(key) ?? null,
    setItem: (key, value) => stored.set(key, value),
  };
  globalThis.Audio = class { pause() {} };
  globalThis.AudioContext = FakeAudioContext;
  const result = await build({
    stdin: {
      contents: 'export * as cadence from "./cadenceNag.ts"; export * as sounds from "./sounds.ts";',
      resolveDir: new URL(".", import.meta.url).pathname,
    },
    bundle: true, format: "esm", platform: "node", write: false,
  });
  ({ cadence, sounds } = await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text).toString("base64")}`));
  sounds.primePacer();
});

beforeEach(async () => {
  sounds.setMuted(false);
  sounds.stopPacer();
  await settled();
  audio.oscillators = [];
});

function player(overrides = {}) {
  return { phase: "riding", seg_idx: 1, elapsed_s: 120, ...overrides };
}

function nag(overrides = {}) {
  return {
    direction: "too_slow", target_cadence_rpm: 90, shake_enabled: true, pacer_volume_pct: 60,
    ...overrides,
  };
}

/** A pacer in the middle of ticking for `player()`. */
async function tickingPacer() {
  const pacer = cadence.createCadencePacer({ play: sounds.playPacer, stop: sounds.stopPacer });
  pacer.observe(player(), true);
  pacer.nag(nag());
  await settled();
  assert.equal(audio.audibleTicks().length, 6, "the pacer is ticking");
  return pacer;
}

const closeTo = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} is not ${expected}`);

test("the pacer ticks once per pedal turn of the target for about four seconds", () => {
  for (const [targetRpm, ticks] of [[60, 4], [75, 5], [90, 6], [110, 7], [120, 8]]) {
    const times = sounds.pacerTickTimesS(targetRpm);
    assert.equal(times.length, ticks, `${targetRpm} rpm`);
    times.forEach((at, turn) => closeTo(at, (turn * 60) / targetRpm));
    assert.ok(times.at(-1) < sounds.PACER_DURATION_S);
  }
  assert.deepEqual(sounds.pacerTickTimesS(10), [0], "even a very slow target is heard");
});

test("every tick is scheduled up front on the audio clock at the target tempo", async () => {
  await tickingPacer();
  const [first, ...rest] = audio.audibleTicks();
  assert.ok(first > 0 && first < 0.2, "starts at once, after the clock is running");
  rest.forEach((at, index) => closeTo(at - first, ((index + 1) * 60) / 90));
});

test("ticks are higher when too slow and lower when too fast", async () => {
  const pitchOf = async (direction) => {
    audio.oscillators = [];
    sounds.playPacer(direction, 90, 60);
    await settled();
    return Math.max(...audio.oscillators.flatMap((o) => o.frequency.points.map((p) => p.value)));
  };
  assert.equal(await pitchOf("too_slow"), 1650 * 1.2);
  assert.equal(await pitchOf("too_fast"), 1650 * 0.8);
});

test("volume scales the pacer without clipping", async () => {
  const peak = async (volumePct) => {
    audio.oscillators = [];
    sounds.playPacer("too_slow", 90, volumePct);
    await settled();
    const [envelope] = audio.oscillators[0].outputs;
    const [output] = envelope.outputs;
    const voices = [...new Set(audio.oscillators.slice(0, 2).flatMap((o) => [...o.outputs]))];
    return output.gain.value * voices.reduce((sum, voice) => sum + Math.max(...voice.gain.points.map((p) => p.value)), 0);
  };
  const [quiet, usual, full] = [await peak(5), await peak(60), await peak(100)];
  assert.ok(0 < quiet && quiet < usual && usual < full && full <= 1, `${quiet} ${usual} ${full}`);
});

test("pausing, leaving or restarting the interval, ending, and switching off silence the ticks", async () => {
  const interruptions = {
    "pausing": [player({ phase: "paused" }), true],
    "the next interval": [player({ seg_idx: 2, elapsed_s: 121 }), true],
    "restarting the interval": [player({ elapsed_s: 100 }), true],
    "finishing": [player({ phase: "finished" }), true],
    "ending the ride": [null, true],
    "turning the nagger off": [player(), false],
  };
  for (const [reason, [state, enabled]] of Object.entries(interruptions)) {
    audio.oscillators = [];
    const pacer = await tickingPacer();
    pacer.observe(player({ elapsed_s: 121 }), true);
    assert.equal(audio.audibleTicks().length, 6, "riding on does not interrupt");
    pacer.observe(state, enabled);
    assert.deepEqual(audio.audibleTicks(), [], reason);
  }
});

test("muting silences ticks already playing and keeps later nags silent", async () => {
  const pacer = await tickingPacer();
  sounds.setMuted(true);
  assert.deepEqual(audio.audibleTicks(), []);
  pacer.nag(nag());
  await settled();
  assert.deepEqual(audio.audibleTicks(), []);
});

test("a pacer stopped before the audio clock starts never ticks", async () => {
  sounds.playPacer("too_slow", 90, 60);
  sounds.stopPacer();
  await settled();
  assert.deepEqual(audio.audibleTicks(), []);
});

test("a nag without a pacer makes no sound", async () => {
  const pacer = cadence.createCadencePacer({ play: sounds.playPacer, stop: sounds.stopPacer });
  pacer.observe(player(), true);
  pacer.nag(nag({ pacer_volume_pct: null }));
  await settled();
  assert.deepEqual(audio.audibleTicks(), []);
});

test("the audio device is released between pacers, and a newer pacer keeps it", async () => {
  await tickingPacer();
  assert.equal(audio.state, "running");
  const replaced = [...audio.oscillators];
  sounds.playPacer("too_fast", 90, 60);
  await settled();
  for (const oscillator of replaced) oscillator.onended?.();
  await settled();
  assert.equal(audio.state, "running", "the replaced pacer's end leaves the new one alone");
  await audio.finish();
  assert.equal(audio.state, "suspended");
});

const SETTINGS = {
  enabled: true, limit_unit: "rpm",
  below_target_rpm: 7, above_target_rpm: 9, below_target_pct: 10, above_target_pct: 12,
  first_nag_delay_s: 3, repeat_interval_s: 8, max_nags: 3,
  shake_enabled: true, pacer_enabled: true, pacer_volume_pct: 60,
};

test("typed numbers are rounded and kept in range, and nonsense keeps the saved value", () => {
  const next = cadence.withNagNumbers(SETTINGS, {
    below_target_rpm: "5.4", above_target_rpm: "99", first_nag_delay_s: "0",
    repeat_interval_s: "", pacer_volume_pct: "loud",
  });
  assert.deepEqual(next, {
    ...SETTINGS, below_target_rpm: 5, above_target_rpm: 25, first_nag_delay_s: 1,
  });
});

test("the worked example names the readings that start a nag", () => {
  assert.deepEqual(cadence.nagLimitsRpm(SETTINGS, 90), { low: 83, high: 99 });
  const percent = { ...SETTINGS, limit_unit: "percent" };
  assert.deepEqual(cadence.nagLimitsRpm(percent, 90), { low: 81, high: 101 });
});
