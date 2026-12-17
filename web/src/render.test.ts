import { describe, expect, it } from "vitest";
import { blinkVisible } from "./render";

describe("blinkVisible", () => {
  it("hides dead cars", () => expect(blinkVisible(false, false, 0)).toBe(false));
  it("shows live cars that are not blinking", () => expect(blinkVisible(true, false, 0.12)).toBe(true));
  it("flashes invulnerable cars at 10 Hz", () => {
    expect(blinkVisible(true, true, 0.02)).toBe(true);
    expect(blinkVisible(true, true, 0.12)).toBe(false);
    expect(blinkVisible(true, true, 0.22)).toBe(true);
  });
});
