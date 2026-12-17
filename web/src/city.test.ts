import { describe, expect, it } from "vitest";
import { PASTELS, TRUNK_RADIUS, buildingStyle, treeCrowns } from "./city";

describe("buildingStyle", () => {
  it("is deterministic per index", () => {
    expect(buildingStyle(7, 30)).toEqual(buildingStyle(7, 30));
  });

  it("keeps step-backs within the proportions", () => {
    for (let i = 0; i < 200; i++) {
      const s = buildingStyle(i, 40).stepBack;
      if (!s) continue;
      expect(s.lowerHeight).toBeGreaterThanOrEqual(0.55 * 40);
      expect(s.lowerHeight).toBeLessThanOrEqual(0.8 * 40);
      expect(s.upperScale).toBeGreaterThanOrEqual(0.6);
      expect(s.upperScale).toBeLessThanOrEqual(0.85);
    }
  });

  it("steps back a quarter to half of buildings", () => {
    let n = 0;
    for (let i = 0; i < 200; i++) if (buildingStyle(i, 40).stepBack) n++;
    expect(n).toBeGreaterThanOrEqual(50);
    expect(n).toBeLessThanOrEqual(100);
  });

  it("uses the pastel list and at most three props", () => {
    for (let i = 0; i < 200; i++) {
      const s = buildingStyle(i, 30);
      expect(PASTELS).toContain(s.color);
      expect(s.props.length).toBeLessThanOrEqual(3);
    }
  });
});

describe("trees", () => {
  it("draws trunks as wide as the sim's tree collider", () => {
    expect(TRUNK_RADIUS).toBe(0.6);
  });
  it("keeps canopies above car roofs", () => {
    for (let i = 0; i < 200; i++) {
      for (const c of treeCrowns(i)) expect(c.y - c.size).toBeGreaterThanOrEqual(2.5);
    }
  });
});
