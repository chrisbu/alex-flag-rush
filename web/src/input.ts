const BITS: Record<string, number> = {
  KeyW: 1, ArrowUp: 1,
  KeyS: 2, ArrowDown: 2,
  KeyA: 4, ArrowLeft: 4,
  KeyD: 8, ArrowRight: 8,
};

/** Converts held key codes to the sim's input bitmask (1 up, 2 down, 4 left, 8 right). */
export function keysToBits(keys: Set<string>): number {
  let bits = 0;
  for (const k of keys) bits |= BITS[k] ?? 0;
  return bits;
}

/** Tracks held driving keys on `target`. */
export function createInput(target: Window): { bits(): number } {
  const held = new Set<string>();
  target.addEventListener("keydown", (e) => {
    if (e.code in BITS) {
      e.preventDefault();
      held.add(e.code);
    }
  });
  target.addEventListener("keyup", (e) => held.delete(e.code));
  target.addEventListener("blur", () => held.clear());
  return { bits: () => keysToBits(held) };
}
