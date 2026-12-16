import { expect, it } from "vitest"
import releases from "./releases.json"
import { version } from "../package.json"
import { version as desktop } from "../src-tauri/tauri.conf.json"
import { highlights, isUpgrade } from "./updateModel"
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

const note = (version: string) => releases.find((entry) => entry.version === version)!

it("summarizes the actual upgrade interval without superseded instructions", () => {
  for (const language of ["fr", "en"] as const) {
    const expected = ["0.12.6", "0.12.5", "0.12.3"].map((v) => note(v)[language][0])
    for (const current of ["0.12.6", "0.12.7"]) {
      const result = highlights([...releases].reverse(), "0.9.2", current, language)
      expect(result).toEqual(expected)
      expect(result.join(" ").length).toBeLessThanOrEqual(220)
    }
    expect(highlights(releases, "0.12.5", "0.12.7", language)).toEqual([
      note("0.12.6")[language][0],
      note("0.12.7")[language][0],
    ])
    expect(highlights(releases, "0.12.5", "0.12.6", language)).toEqual(note("0.12.6")[language])
    expect(highlights(releases, "0.12.6", "0.12.7", language)).toEqual(note("0.12.7")[language])
    expect(highlights(releases, "0.12.7", "0.12.8", language)).toEqual(note("0.12.8")[language])
    expect(highlights(releases, "0.9.2", "0.12.8", language)).toEqual([
      note("0.12.8")[language][0],
      ...expected.slice(0, 2),
    ])
  }
})

it("keeps the latest advice on the same topic and skips duplicates and oversized lines", () => {
  const change = (version: string, text: string, topic?: string) => ({
    version, fr: [text], en: [text], topic,
  })
  const updates = [
    change("1.0.10", "new", "scan"),
    change("1.0.9", "obsolete", "scan"),
    change("1.0.8", "a".repeat(145)),
    change("1.0.7", "b".repeat(100)),
    change("1.0.6", "new"),
    change("1.0.5", "short"),
    change("1.0.11", "future"),
    change("1.0.4", "already installed"),
    change("1.0.03", "invalid"),
  ]
  expect(highlights(updates, "1.0.4", "1.0.10", "fr")).toEqual(["new", "a".repeat(145), "short"])
  expect(highlights(updates, "1.0.8", "1.0.10", "en")).toEqual(["new"])
})

it("does not invent a previous version on a fresh install, repeat or downgrade", () => {
  for (const old of [null, "", "0.9", "0.12.7", "0.12.8", "0.9.4294967296"]) {
    expect(highlights(releases, old, "0.12.7", "fr")).toEqual(note("0.12.7").fr)
  }
})
