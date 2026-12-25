import { describe, expect, it } from "vitest";
import {
  formatBytes,
  formatDuration,
  hostOf,
  plural,
  relativeTime,
  sourceKindLabel,
  toLocalInput,
  triggerLabel,
  truncate,
} from "./format";

describe("format helpers", () => {
  it("formats byte sizes", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
    expect(formatBytes(null)).toBe("—");
  });

  it("describes when something happened", () => {
    const now = Date.now();
    expect(relativeTime(new Date(now - 5_000).toISOString())).toBe("just now");
    expect(relativeTime(new Date(now - 5 * 60_000).toISOString())).toBe("5 min ago");
    expect(relativeTime(new Date(now - 2 * 86_400_000).toISOString())).toBe("2 days ago");
    expect(relativeTime(null)).toBe("never");
  });

  it("formats durations", () => {
    expect(formatDuration(450)).toBe("450 ms");
    expect(formatDuration(2500)).toBe("2.5 s");
  });

  it("labels triggers in plain language", () => {
    expect(triggerLabel({ kind: "daily", time: "08:30" })).toBe("Every day at 08:30");
    expect(triggerLabel({ kind: "interval", minutes: 15 })).toBe("Every 15 min");
    expect(triggerLabel({ kind: "manual" })).toBe("Run manually");
  });

  it("extracts hosts and labels source kinds", () => {
    expect(hostOf("https://www.bbc.co.uk/news/technology")).toBe("bbc.co.uk");
    expect(hostOf("not a url")).toBe("not a url");
    expect(sourceKindLabel("primary")).toBe("Primary source");
    expect(sourceKindLabel("document")).toBe("Your document");
  });

  it("truncates without splitting words badly and pluralises", () => {
    expect(truncate("hello world", 20)).toBe("hello world");
    expect(truncate("hello world", 8)).toBe("hello w…");
    expect(plural(1, "file")).toBe("1 file");
    expect(plural(2, "file")).toBe("2 files");
  });

  it("converts ISO timestamps for datetime-local inputs", () => {
    const iso = new Date(2026, 0, 31, 9, 30).toISOString();
    expect(toLocalInput(iso)).toBe("2026-01-31T09:30");
    expect(toLocalInput(null)).toBe("");
  });
});
