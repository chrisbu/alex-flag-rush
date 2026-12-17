import { describe, expect, it } from "vitest";
import { formatTime, ordinal } from "./raceHud";

describe("formatTime", () => {
  it("shows minutes, seconds and hundredths", () => {
    expect(formatTime(65.321)).toBe("1:05.32");
    expect(formatTime(0)).toBe("0:00.00");
  });

  it("shows dashes when there is no time", () => {
    expect(formatTime(Infinity)).toBe("--:--.--");
    expect(formatTime(-1)).toBe("--:--.--");
  });
});

describe("ordinal", () => {
  it("formats race position out of the field", () => {
    expect(ordinal(0, 6)).toBe("P1/6");
    expect(ordinal(5, 6)).toBe("P6/6");
  });
});
