import { describe, expect, it } from "vitest";
import { keysToBits } from "./input";

describe("keysToBits", () => {
  it("maps W to accelerate", () => expect(keysToBits(new Set(["KeyW"]))).toBe(1));
  it("combines arrow up and D", () => expect(keysToBits(new Set(["ArrowUp", "KeyD"]))).toBe(9));
  it("does not double-count A and ArrowLeft", () => expect(keysToBits(new Set(["KeyA", "ArrowLeft"]))).toBe(4));
  it("is zero with no keys", () => expect(keysToBits(new Set())).toBe(0));
});
