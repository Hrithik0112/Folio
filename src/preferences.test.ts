import { describe, expect, it } from "vitest";
import { paneWidth } from "./preferences";
import { errorMessage, jobActive } from "./native";

describe("shell preferences", () => {
  it("clamps navigation and article widths independently", () => {
    expect(paneWidth("navigation", 100)).toBe(180);
    expect(paneWidth("navigation", 1000)).toBe(320);
    expect(paneWidth("list", 250)).toBe(250);
    expect(paneWidth("list", Number.NaN)).toBe(300);
  });
});

describe("native status", () => {
  it("polls only queued and running jobs", () => {
    const job = { id: "scan", filesFound: 3, unreadableEntries: 0 };
    expect(jobActive(null)).toBe(false);
    expect(jobActive({ ...job, status: "running" })).toBe(true);
    expect(jobActive({ ...job, status: "cancelled" })).toBe(false);
  });

  it("reads a structured command error", () => {
    expect(errorMessage({ code: "storage", message: "Storage error" })).toBe(
      "Storage error",
    );
    expect(errorMessage(null)).toContain("Try again");
  });
});
