import { describe, expect, it } from "vitest";
import { Pool } from "./pool";

describe("Pool", () => {
  it("hands out at most cap items and reuses released ones", () => {
    let made = 0;
    const p = new Pool(() => ({ id: made++ }), 2);
    const a = p.take();
    const b = p.take();
    expect(a).not.toBeNull();
    expect(b).not.toBeNull();
    expect(p.take()).toBeNull();
    expect(p.live).toBe(2);
    p.release(a!);
    expect(p.live).toBe(1);
    expect(p.take()).toBe(a);
    expect(made).toBe(2);
  });
});
