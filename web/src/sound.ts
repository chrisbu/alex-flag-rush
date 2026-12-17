const GEARS = 5;
const BASE_HZ = 55;
const SPAN_HZ = 165;
const MAX_HZ = 220;
const IDLE_RPM = 0.35;
const BASH_MIN = 2;
const BASH_SPAN = 20;
const HEARING_RANGE = 250;

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

/** Engine pitch and loudness with fake gear shifts: pitch climbs through each speed band, then drops. */
export function engineNote(speed: number, topSpeed: number, throttle: number): { freq: number; gain: number } {
  const frac = clamp01(Math.abs(speed) / topSpeed);
  const gear = Math.min(GEARS - 1, Math.floor(frac * GEARS));
  const within = frac >= 1 ? 1 : frac * GEARS - gear;
  const rpm = IDLE_RPM + (1 - IDLE_RPM) * within;
  const freq = Math.min(MAX_HZ, BASE_HZ + rpm * SPAN_HZ * (0.6 + (0.4 * gear) / (GEARS - 1)));
  return { freq, gain: 0.25 + 0.35 * Math.max(0, throttle) + 0.2 * frac };
}

/** Impact loudness: silent below 2 m/s, full at 22 m/s. */
export function bashGain(impact: number): number {
  return clamp01((impact - BASH_MIN) / BASH_SPAN);
}

/** Loudness of a sound `d` metres away, silent beyond 250 m. */
export function distanceGain(d: number): number {
  return clamp01(1 - d / HEARING_RANGE) ** 2;
}
