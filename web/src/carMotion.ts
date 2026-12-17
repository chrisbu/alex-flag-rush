const MAX_ROLL = 0.105;
const MAX_PITCH = 0.052;
const ROLL_PER = 0.004;

/** New wheel angle after rolling `speed * dt` metres on a wheel of `radius`. */
export function wheelSpin(angle: number, speed: number, radius: number, dt: number): number {
  return angle + (speed * dt) / radius;
}

const clamp = (v: number, m: number) => Math.max(-m, Math.min(m, v));

/** Body roll (lean out of the turn) and pitch (squat on throttle, dive on braking). */
export function leanTarget(steer: number, speed: number, throttle: number): { roll: number; pitch: number } {
  const braking = throttle < 0 && speed > 2;
  const pitch = throttle > 0 ? -throttle * MAX_PITCH : braking ? -throttle * MAX_PITCH : 0;
  return { roll: clamp(-steer * Math.abs(speed) * ROLL_PER, MAX_ROLL), pitch: clamp(pitch, MAX_PITCH) };
}

/** Exponential ease of `current` toward `target` at `rate` per second. */
export function approach(current: number, target: number, rate: number, dt: number): number {
  return target + (current - target) * Math.exp(-rate * dt);
}
