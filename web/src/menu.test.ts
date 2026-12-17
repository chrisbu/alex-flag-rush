import { describe, expect, it } from "vitest";
import { parseSeed, rebalance } from "./menu";

const S = (speed: number, cornering: number, grip: number) => ({ speed, cornering, grip });
const sum = (s: { speed: number; cornering: number; grip: number }) => s.speed + s.cornering + s.grip;

describe("rebalance", () => {
  it("takes points from the largest other stat first", () => expect(rebalance(S(5, 5, 5), "speed", 10)).toEqual(S(10, 2, 3)));
  it("gives points to the smallest other stat first", () => expect(rebalance(S(10, 2, 3), "speed", 4)).toEqual(S(4, 6, 5)));
  it("clamps to the minimum", () => {
    const r = rebalance(S(5, 5, 5), "grip", 0);
    expect(r.grip).toBe(1);
    expect(sum(r)).toBe(15);
    for (const v of Object.values(r)) expect(v >= 1 && v <= 10).toBe(true);
  });
  it("clamps to the maximum", () => expect(rebalance(S(5, 5, 5), "speed", 99).speed).toBe(10));
});

describe("parseSeed", () => {
  it("accepts a number", () => expect(parseSeed("123")).toBe(123));
  it("rejects blank, text and negatives", () => {
    expect(parseSeed("")).toBeNull();
    expect(parseSeed("abc")).toBeNull();
    expect(parseSeed("-4")).toBeNull();
  });
  it("accepts the u32 maximum only", () => {
    expect(parseSeed("4294967295")).toBe(4294967295);
    expect(parseSeed("4294967296")).toBeNull();
  });
});
