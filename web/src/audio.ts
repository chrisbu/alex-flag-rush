import { bashGain, distanceGain, engineNote } from "./sound";

const MASTER = 0.6;
const SMOOTH = 0.05;
const SKID_GAIN = 0.35;

export type MatchSound = {
  update(speed: number, topSpeed: number, throttle: number, skid: number): void;
  bash(impact: number): void;
  boom(distance: number): void;
  ding(): void;
  /** Start-light beep; GO is higher and longer. */
  beep(go: boolean): void;
  stop(): void;
};

/** Session-wide synthesised audio: one context, a mute switch, and per-match voices. */
export function createAudio() {
  const ctx = new AudioContext();
  const master = ctx.createGain();
  master.gain.value = MASTER;
  const comp = ctx.createDynamicsCompressor();
  master.connect(comp).connect(ctx.destination);
  let muted = false;

  const noise = ctx.createBuffer(1, ctx.sampleRate * 2, ctx.sampleRate);
  const data = noise.getChannelData(0);
  for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;

  document.addEventListener("visibilitychange", () => {
    if (document.hidden) void ctx.suspend();
    else void ctx.resume();
  });

  /** A noise source playing from now, optionally looping. */
  function noiseSource(loop: boolean): AudioBufferSourceNode {
    const s = ctx.createBufferSource();
    s.buffer = noise;
    s.loop = loop;
    return s;
  }

  /** A gain node starting at `v`, routed to `dest`. */
  function gain(v: number, dest: AudioNode): GainNode {
    const g = ctx.createGain();
    g.gain.value = v;
    g.connect(dest);
    return g;
  }

  return {
    ctx,
    get muted() {
      return muted;
    },
    /** Resumes the context; must be called from a user gesture. */
    unlock() {
      void ctx.resume();
    },
    toggleMute(): boolean {
      muted = !muted;
      master.gain.setTargetAtTime(muted ? 0 : MASTER, ctx.currentTime, 0.02);
      return muted;
    },
    /** Starts the looping engine and skid voices for one match. */
    startMatch(): MatchSound {
      const bus = gain(1, master);

      const engineGain = gain(0, bus);
      const lowpass = ctx.createBiquadFilter();
      lowpass.type = "lowpass";
      lowpass.connect(engineGain);
      const saw = ctx.createOscillator();
      saw.type = "sawtooth";
      const sub = ctx.createOscillator();
      sub.type = "square";
      const subGain = gain(0.5, lowpass);
      saw.connect(lowpass);
      sub.connect(subGain);

      const skidGain = gain(0, bus);
      const hiss = noiseSource(true);
      const band = ctx.createBiquadFilter();
      band.type = "bandpass";
      band.frequency.value = 2500;
      band.Q.value = 1.5;
      hiss.connect(band).connect(skidGain);
      const squeal = ctx.createOscillator();
      squeal.type = "triangle";
      squeal.frequency.value = 950;
      const vibrato = ctx.createOscillator();
      vibrato.frequency.value = 7;
      const vibratoDepth = ctx.createGain();
      vibratoDepth.gain.value = 40;
      vibratoDepth.connect(squeal.frequency);
      vibrato.connect(vibratoDepth);
      squeal.connect(gain(0.25, skidGain));

      const loops = [saw, sub, hiss, squeal, vibrato];
      let stopped = false;
      loops.forEach((o) => o.start());

      return {
        update(speed, topSpeed, throttle, skid) {
          const t = ctx.currentTime;
          const n = engineNote(speed, topSpeed, throttle);
          saw.frequency.setTargetAtTime(n.freq, t, SMOOTH);
          sub.frequency.setTargetAtTime(n.freq / 2, t, SMOOTH);
          lowpass.frequency.setTargetAtTime(n.freq * 4, t, SMOOTH);
          engineGain.gain.setTargetAtTime(n.gain * 0.35, t, SMOOTH);
          skidGain.gain.setTargetAtTime(skid * SKID_GAIN, t, SMOOTH);
        },
        bash(impact) {
          const k = bashGain(impact);
          if (k === 0) return;
          const t = ctx.currentTime;
          const thump = ctx.createOscillator();
          thump.frequency.setValueAtTime(90, t);
          thump.frequency.exponentialRampToValueAtTime(45, t + 0.25);
          const tg = gain(0, bus);
          tg.gain.setValueAtTime(k, t);
          tg.gain.exponentialRampToValueAtTime(0.001, t + 0.3);
          thump.connect(tg);
          thump.start(t);
          thump.stop(t + 0.3);
          const clang = noiseSource(false);
          const hp = ctx.createBiquadFilter();
          hp.type = "highpass";
          hp.frequency.value = 1500;
          const cg = gain(0, bus);
          cg.gain.setValueAtTime(k * 0.6, t);
          cg.gain.exponentialRampToValueAtTime(0.001, t + 0.18);
          clang.connect(hp).connect(cg);
          clang.start(t);
          clang.stop(t + 0.2);
        },
        boom(distance) {
          const k = distanceGain(distance);
          if (k === 0) return;
          const t = ctx.currentTime;
          const rumble = noiseSource(false);
          const lp = ctx.createBiquadFilter();
          lp.type = "lowpass";
          lp.frequency.setValueAtTime(1200, t);
          lp.frequency.exponentialRampToValueAtTime(80, t + 1.2);
          const rg = gain(0, bus);
          rg.gain.setValueAtTime(k, t);
          rg.gain.exponentialRampToValueAtTime(0.001, t + 1.3);
          rumble.connect(lp).connect(rg);
          rumble.start(t);
          rumble.stop(t + 1.4);
          const drop = ctx.createOscillator();
          drop.frequency.setValueAtTime(90, t);
          drop.frequency.exponentialRampToValueAtTime(30, t + 0.8);
          const dg = gain(0, bus);
          dg.gain.setValueAtTime(k * 0.9, t);
          dg.gain.exponentialRampToValueAtTime(0.001, t + 0.9);
          drop.connect(dg);
          drop.start(t);
          drop.stop(t + 0.9);
        },
        ding() {
          const t = ctx.currentTime;
          [1320, 1760].forEach((f, i) => {
            const o = ctx.createOscillator();
            o.frequency.value = f;
            const g = gain(0, bus);
            const at = t + i * 0.12;
            g.gain.setValueAtTime(0.35, at);
            g.gain.exponentialRampToValueAtTime(0.001, at + 0.25);
            o.connect(g);
            o.start(at);
            o.stop(at + 0.26);
          });
        },
        beep(go: boolean) {
          const t = ctx.currentTime;
          const len = go ? 0.6 : 0.25;
          const o = ctx.createOscillator();
          o.type = "square";
          o.frequency.value = go ? 880 : 440;
          const g = gain(0, bus);
          g.gain.setValueAtTime(0.25, t);
          g.gain.exponentialRampToValueAtTime(0.001, t + len);
          o.connect(g);
          o.start(t);
          o.stop(t + len + 0.01);
        },
        stop() {
          if (stopped) return;
          stopped = true;
          const t = ctx.currentTime;
          bus.gain.setTargetAtTime(0, t, 0.05);
          loops.forEach((o) => o.stop(t + 0.3));
          setTimeout(() => bus.disconnect(), 400);
        },
      };
    },
  };
}
