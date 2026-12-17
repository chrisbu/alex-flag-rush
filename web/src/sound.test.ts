import { describe, expect, it } from "vitest";
import { bashGain, distanceGain, engineNote } from "./sound";

describe("engineNote", () => {
  it("idles near 55 Hz", () => {
    expect(engineNote(0, 50, 0).freq).toBeCloseTo(55 + 0.35 * 165 * 0.6, 0);
  });
  it("rises within a gear", () => {
    expect(engineNote(8, 50, 1).freq).toBeGreaterThan(engineNote(3, 50, 1).freq);
  });
  it("drops across a shift", () => {
    expect(engineNote(0.199 * 50, 50, 1).freq).toBeGreaterThan(engineNote(0.201 * 50, 50, 1).freq);
  });
  it("stays at or below 220 Hz", () => {
    expect(engineNote(50, 50, 1).freq).toBeLessThanOrEqual(220);
    expect(engineNote(70, 50, 1).freq).toBeLessThanOrEqual(220);
  });
  it("is louder on throttle", () => {
    expect(engineNote(20, 50, 1).gain).toBeGreaterThan(engineNote(20, 50, 0).gain);
  });
});

describe("bashGain", () => {
  it("is silent for taps and full for big hits", () => {
    expect(bashGain(1)).toBe(0);
    expect(bashGain(30)).toBe(1);
    const mid = bashGain(10);
    expect(mid).toBeGreaterThan(0);
    expect(mid).toBeLessThan(1);
  });
});

describe("distanceGain", () => {
  it("fades to silence at 250 m", () => {
    expect(distanceGain(0)).toBe(1);
    expect(distanceGain(250)).toBe(0);
    expect(distanceGain(400)).toBe(0);
    expect(distanceGain(50)).toBeGreaterThan(distanceGain(100));
  });
});
