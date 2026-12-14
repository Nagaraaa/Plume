import { describe, expect, it } from "vitest"
import { preferenceData, type AppInfo, type Log } from "./model"
import { recentTargets } from "./removals"

const name = "PolarisNotes 3.12.4-127"
const app = { id: "app1", name, family: "sample" } as AppInfo
const removal = { app, receipt: "current-session" }
const entry: Log = { date: "14/12/2026 10:15", name, action: "Entrée retirée de Windows" }

describe("post-uninstall scan", () => {
  it("only starts automatically with explicit opt-in", () => {
    expect(preferenceData(null).after).toBe("ask")
    for (const after of [true, false, "ask", "unknown", null])
      expect(preferenceData(JSON.stringify({ after })).after).toBe("ask")
    expect(preferenceData(JSON.stringify({ after: "auto" })).after).toBe("auto")
  })

  it("never recovers a receipt from the journal", () => {
    expect(recentTargets([], [{ ...entry, ...removal }], [])).toEqual([{ name, date: entry.date }])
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
    expect(recentTargets([], [null as unknown as Log, { ...entry, name: "C:/sample" }], [])).toEqual([])
  })

  it("limits the list to the 20 most recent distinct apps", () => {
    const logs = Array.from({ length: 25 }, (_, i) => ({ ...entry, name: "Sample " + i }))
    const rows = recentTargets([], logs, [])
    expect(rows).toHaveLength(20)
    expect(rows.at(-1)?.name).toBe("Sample 19")
  })
})
