import { expect, it } from "vitest"
import releases from "./releases.json"
import { version } from "../package.json"
import { version as desktop } from "../src-tauri/tauri.conf.json"
import { isUpgrade } from "./updateModel"
import { preferenceData } from "./model"

it("only an explicit opt-in enables startup requests", () => {
  for (const raw of [
    null,
    "{}",
    '{"checkUpdates":"true"}',
    '{"checkUpdates":1}',
    "not json",
  ]) {
    expect(preferenceData(raw).checkUpdates).toBe(false)
  }
  expect(preferenceData('{"checkUpdates":true}').checkUpdates).toBe(true)
})
it("distinguishes a new release from a fresh install, a repeat or a downgrade", () => {
  for (const old of [null, "", "0.8", "0.8.0", "0.10.0", "0.8.0-rc", "1.0.0", "0.01.0"]) {
    expect(isUpgrade(old, "0.8.0")).toBe(false)
  }
  expect(isUpgrade("0.7.0", "0.8.0")).toBe(true)
  expect(isUpgrade("0.8.0", "0.8.1")).toBe(true)
  expect(isUpgrade("0.8.1", "0.8.0")).toBe(false)
  expect(isUpgrade("0.9.9", "0.10.0")).toBe(true)
  expect(isUpgrade("0.9.9", "1.0.0")).toBe(true)
})
it("ships ordered bilingual notes matching the compiled version", () => {
  expect(releases[0].version).toBe(version)
  expect(version).toBe(desktop)
  for (const [i, note] of releases.entries()) {
    if (i) expect(isUpgrade(note.version, releases[i - 1].version)).toBe(true)
    for (const lines of [note.fr, note.en]) {
      expect(lines.length).toBeGreaterThan(0)
      expect(lines.length).toBeLessThanOrEqual(3)
      for (const line of lines) {
        expect(line.trim().length).toBeGreaterThan(0)
        expect(line.length).toBeLessThanOrEqual(180)
      }
    }
  }
})
