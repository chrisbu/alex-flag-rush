import { describe, expect, it } from "vitest";
import { approach, leanTarget, wheelSpin } from "./carMotion";

describe("wheelSpin", () => {
  it("advances by distance over radius", () => {
    expect(wheelSpin(0, 10, 0.5, 0.1)).toBeCloseTo(2);
  });
  it("spins backwards in reverse", () => {
    expect(wheelSpin(0, -10, 0.5, 0.1)).toBeCloseTo(-2);
  });
});

describe("leanTarget", () => {
  it("rolls away from the turn, clamped", () => {
    const l = leanTarget(1, 40, 0);
    expect(l.roll).toBeCloseTo(-0.105, 6);
    expect(l.pitch).toBe(0);
  });
  it("rolls the other way for the other turn", () => {
    expect(leanTarget(-1, 10, 0).roll).toBeGreaterThan(0);
  });
  it("squats under throttle", () => {
    expect(leanTarget(0, 0, 1).pitch).toBeCloseTo(-0.052, 6);
  });
  it("dives under braking", () => {
    expect(leanTarget(0, 20, -1).pitch).toBeCloseTo(0.052, 6);
  });
});

describe("approach", () => {
  it("moves partway in a short step", () => {
    const v = approach(0, 1, 10, 0.05);
    expect(v).toBeGreaterThan(0);
    expect(v).toBeLessThan(1);
  });
  it("arrives after a long step", () => {
    expect(approach(0, 1, 10, 10)).toBeCloseTo(1);
  });
});
