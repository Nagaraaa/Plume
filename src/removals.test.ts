import { describe, expect, it } from "vitest"
import { formatSize, preferenceData, type AppInfo, type Log } from "./model"
import { delayedTargets, recentTargets, unconfirmedTargets } from "./removals"

const name = "PolarisNotes 3.12.4-127"
const app = { id: "app1", name, family: "sample" } as AppInfo
const removal = { app, receipt: "current-session" }
const entry: Log = { date: "14/12/2026 10:15", name, action: "Entrée retirée de Windows" }

describe("post-uninstall scan", () => {
  it("never inherits automatic scans from previous preferences", () => {
    expect(preferenceData(null)).not.toHaveProperty("after")
    for (const after of [true, false, "ask", "auto", "prompt", null])
      expect(preferenceData(JSON.stringify({ after }))).not.toHaveProperty("after")
  })

  it("spells out small file sizes in French and keeps registry placeholders empty", () => {
    expect(formatSize(0)).toBe("—")
    expect(formatSize(1)).toBe("1 octet")
    expect(formatSize(25)).toBe("25 octets")
    expect(formatSize(1024)).toBe("1 Ko")
    expect(formatSize(25, "en")).toBe("25 B")
  })

  it("never recovers a receipt from the journal", () => {
    expect(recentTargets([], [{ ...entry, ...removal }], [])).toEqual([
      { name, date: entry.date },
    ])
  })
  it("only preselects the most recent mode within the same removal", () => {
    const deep = { ...entry, ...removal, action: "Analyse approfondie · 3 résultats · Partielle" }
    const normal = { ...entry, action: "Analyse ciblée · 1 résultat" }
    expect(recentTargets([], [deep, normal, entry], [])).toEqual([
      { name, date: entry.date, lastMode: "deep" },
    ])
    expect(recentTargets([removal], [normal, deep, entry], [])).toEqual([
      { name, date: entry.date, lastMode: "standard", removal },
    ])
    expect(recentTargets([], [entry, deep, entry], [])).toEqual([{ name, date: entry.date }])
    expect(recentTargets([], [deep, entry], [app])).toEqual([])
    expect(recentTargets([], [deep], [])).toEqual([])
    for (const action of ["Retrait manuel · 4 résultats", "Analyse approfondie · x"]) {
      expect(recentTargets([], [{ ...deep, action }, entry], [])).toEqual([{ name, date: entry.date }])
    }
  })

  it("keeps the most recent session receipt and date just once", () => {
    expect(
      recentTargets(
        [removal, { ...removal, receipt: "previous" }],
        [entry, { ...entry, name: name.toLowerCase(), date: "13/12/2026 10:15" }],
        [],
      ),
    ).toEqual([{ name, date: entry.date, removal }])
  })

  it("does not offer an installed app or a replacement", () => {
    expect(recentTargets([], [entry], [app])).toEqual([])
    for (const current of [
      { ...app, name: "Replacement", family: "" },
      { ...app, id: "other", name: name.toLowerCase(), family: "" },
      { ...app, id: "other", name: "Replacement" },
    ])
      expect(recentTargets([removal], [entry], [current])).toEqual([])
  })

  it("filters incomplete or superseded removals and unsafe names", () => {
    for (const action of [
      "Désinstallation demandée",
      "Entrée toujours présente",
      "Redémarrage demandé",
      "Désinstallation interrompue",
      "Vérification impossible",
    ])
      expect(recentTargets([], [{ ...entry, action }, entry], [])).toEqual([])
    expect(
      recentTargets([], [null as unknown as Log, { ...entry, name: "C:/sample" }], []),
    ).toEqual([])
  })

  it("limits the list to the 20 most recent distinct apps", () => {
    const logs = Array.from({ length: 25 }, (_, i) => ({ ...entry, name: "Sample " + i }))
    const rows = recentTargets([], logs, [])
    expect(rows).toHaveLength(20)
    expect(rows.at(-1)?.name).toBe("Sample 19")
  })
})

describe("unconfirmed uninstalls", () => {
  const installed = { ...app, protected: false, kind: "EXE" as const, version: "3.12.4" }
  const present = { ...entry, action: "Entrée toujours présente" }
  const live = { name, preview: installed, pending: "in-memory-check" }

  it("uses only the current inventory for a journal preview", () => {
    const forged = {
      ...present,
      name: " " + name.toLowerCase() + " ",
      removal,
      completed: true,
      preview: { ...installed, id: "another" },
      pending: "from-log",
      receipt: "from-log",
    }
    const rows = unconfirmedTargets(null, [forged, present], [installed])
    expect(rows).toEqual([{ name, preview: installed, date: present.date }])
    expect(rows[0].preview).toBe(installed)
  })

  it("requires one exact, unprotected match and counts all namesakes", () => {
    for (const inventory of [
      [],
      [{ ...installed, protected: true }],
      [{ ...installed, missing: true, canHide: true }],
      [{ ...installed, name: name + " Plus" }],
      [installed, { ...installed, id: "second", name: name.toUpperCase() }],
      [installed, { ...installed, id: "protected", protected: true }],
    ])
      expect(unconfirmedTargets(undefined, [present], inventory)).toEqual([])
  })

  it("only considers the latest uninstall event for each name, even in the same minute", () => {
    for (const action of [
      "Désinstallation demandée",
      "Désinstallation interrompue",
      "Désinstallation annulée",
      "Désinstallation annulée.",
      "Vérification impossible",
      "Entrée retirée de Windows",
      "Redémarrage demandé",
    ]) {
      const later = { ...entry, name: name.toUpperCase(), action }
      expect(unconfirmedTargets(null, [later, present], [installed])).toEqual([])
      expect(unconfirmedTargets(null, [present, later], [installed])).toHaveLength(1)
    }
    const unrelated = { ...entry, action: "Démarrage suspendu" }
    expect(unconfirmedTargets(null, [unrelated, present, entry], [installed])).toHaveLength(1)
  })

  it("ignores malformed history and never promotes it to a pending check", () => {
    const malformed = [null, {}, { ...present, action: 42 }, { ...present, date: null }]
    expect(unconfirmedTargets(null, malformed as unknown as Log[], [installed])).toEqual([])
    expect(unconfirmedTargets({ ...live, pending: " " }, [], [installed])).toEqual([])
    expect(unconfirmedTargets({ ...live, name: "Other" }, [], [installed])).toEqual([])
  })

  it("keeps a live check first, without a receipt, with or without a journal", () => {
    const current = { ...installed, bytes: 42 }
    const other = { ...installed, name: "Sample 2", id: "second", family: "" }
    const older = { ...present, name: other.name }
    const rows = unconfirmedTargets(
      { ...live, removal, completed: true },
      [older, present, present],
      [current, other],
    )
    expect(rows).toEqual([
      { ...live, preview: current },
      { name: other.name, preview: other, date: older.date },
    ])
    expect(rows[0].preview).toBe(current)
    expect(unconfirmedTargets(live, [], [installed])).toEqual([live])
  })

  it("retains a check for an absent app but blocks replacements and stale suggestions", () => {
    expect(unconfirmedTargets(live, [], [])).toEqual([live])
    expect(unconfirmedTargets(null, [present], [])).toEqual([])
    for (const replacement of [
      { ...installed, version: "4" },
      { ...installed, name: "New name", family: "" },
      { ...installed, id: "another", family: "" },
      { ...installed, id: "another", name: "Same family" },
      { ...installed, protected: true },
    ])
      expect(unconfirmedTargets(live, [present], [replacement])).toEqual([])
    const protectedApp = { ...installed, protected: true }
    expect(unconfirmedTargets({ ...live, preview: protectedApp }, [], [])).toEqual([])
  })

  it("limits the section to five distinct previews including the live check", () => {
    const apps = Array.from({ length: 8 }, (_, i) => ({
      ...installed,
      id: "demo-" + i,
      name: "Sample " + i,
      family: "",
    }))
    const history = apps.map((item) => ({ ...present, name: item.name }))
    const rows = unconfirmedTargets(live, history, [installed, ...apps])
    expect(rows.map((item) => item.name)).toEqual([
      name,
      "Sample 0",
      "Sample 1",
      "Sample 2",
      "Sample 3",
    ])
  })
})

it("suggests the name of a late removal without trusting a historical receipt", () => {
  const stale = { ...entry, action: "Entrée toujours présente", ...removal, pending: "invalid" }
  expect(delayedTargets([stale, stale], [], [])).toEqual([{ name, date: entry.date }])
  expect(delayedTargets([stale], [app], [])).toEqual([])
  expect(delayedTargets([stale], [], [{ name, removal }])).toEqual([])
  expect(delayedTargets([entry, stale], [], [])).toEqual([])
  expect(delayedTargets([{ ...stale, name: "C:/file" }], [], [])).toEqual([])
  expect(delayedTargets([{ ...entry, action: "Redémarrage demandé" }, stale], [], [])).toEqual(
    [],
  )
})
