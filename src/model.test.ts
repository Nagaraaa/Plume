import { it, expect } from "vitest"
import { AppInfo, refine, formatSize, displayDate, manualReview } from "./model"
const apps = [
  { name: "Éditeur 10", publisher: "Alpha", kind: "Store", version: "2", bytes: 1056 },
  { name: "Éditeur 2", publisher: "Alpha", kind: "MSI", version: "3", bytes: 9 },
  { name: "Beta", publisher: "Nord", kind: "EXE", version: "10", bytes: 0 },
] as AppInfo[]
it("recherche sur plusieurs champs, sans accents", () =>
  expect(refine(apps, "alpha editeur", 0, "name", false).map((a) => a.name)).toEqual([
    "Éditeur 2",
    "Éditeur 10",
  ]))
it("sépare les paquets Store", () => expect(refine(apps, "", 2, "name", false)).toEqual([apps[0]]))
it("réserve le retrait manuel aux programmes admissibles et aux entrées orphelines vérifiées", () => {
  const missing = { ...apps[2], protected: true, missing: true }
  expect(manualReview(apps[0])).toBe(false)
  expect(manualReview(apps[2])).toBe(true)
  expect(manualReview(missing)).toBe(false)
  expect(manualReview({ ...missing, canHide: true })).toBe(true)
  expect(manualReview({ ...missing, canHide: true, kind: "MSI" })).toBe(false)
})
it("garde les tailles inconnues à la fin", () =>
  expect(refine(apps, "", 0, "bytes", true).map((a) => a.bytes)).toEqual([1056, 9, 0]))
it("préserve les données sources et les valeurs manquantes", () => {
  expect(apps[0].name).toBe("Éditeur 10")
  expect(displayDate("")).toBe("—")
  expect(formatSize(0)).toBe("—")
  expect(formatSize(1024)).toBe("1 Ko")
})

import { allowedRows, preferenceData, Finding, findingCaption } from "./model"
it("allège les lignes protégées sans perdre le motif ni modifier les rapports", () => {
  const row = { category: "Registre", note: "2 valeurs · lecture seule", partial: false }
  expect(findingCaption(row)).toBe("2 valeurs")
  expect(findingCaption({ ...row, partial: true })).toBe("2 valeurs · Analyse partielle")
  expect(findingCaption({ ...row, note: "Lecture seule" })).toBe("")
  expect(row.note).toBe("2 valeurs · lecture seule")
})
it("garde les avertissements utiles et évite de répéter le mode manuel", () => {
  const row = {
    category: "Programme local",
    note: "Retrait manuel · programme de la session",
    partial: false,
  }
  expect(findingCaption(row)).toBe("Programme local")
  expect(findingCaption({ ...row, note: "Application protégée · lecture seule" })).toBe(
    "Application protégée",
  )
  expect(
    findingCaption({ ...row, note: "Nom exact · peut contenir des données personnelles" }),
  ).toContain("données personnelles")
})
it("les exclusions ignorent la casse et les clés protégées ne sont pas cochables", () => {
  const rows = [
    { path: "C:\\Example", movable: true },
    { path: "HKLM", movable: false },
    { path: "C:\\Okay", movable: true },
  ] as Finding[]
  expect(allowedRows(rows, ["c:\\example"], false)).toEqual([rows[2]])
  expect(allowedRows(rows, ["c:\\example"], true)).toEqual(rows)
})
it("conserve les choix de la première version", () => {
  const p = preferenceData(
    JSON.stringify({ theme: "light", dense: true, columns: { when: false } }),
  )
  expect(p).toMatchObject({
    theme: "light",
    dense: true,
    columns: { name: true, when: false },
    layout: "list",
    mode: "standard",
    checkpoint: false,
  })
})
it("ne persiste jamais le retrait manuel comme mode par défaut", () => {
  const p = preferenceData('{"mode":"force","ignored":[123,false],"columns":{"name":false}}')
  expect(p.mode).toBe("standard")
  expect(p.ignored).toEqual([])
  expect(p.columns.name).toBe(true)
  expect(preferenceData("invalid").layout).toBe("list")
})
it("tri numérique de dix mille lignes", () => {
  const source = Array.from({ length: 10000 }, (_, i) => ({
    ...apps[0],
    name: "Outil " + (10000 - i),
  }))
  expect(refine(source, "outil alpha", 0, "name", false)[9].name).toBe("Outil 10")
})

import { exclusionPath, overlapsExclusion } from "./model"
it("protège les enfants et le parent qui contient une exclusion", () => {
  const paths = ["c:\\profil\\notes\\projets"]
  expect(overlapsExclusion("C:\\Profil\\Notes", paths)).toBe(true)
  expect(overlapsExclusion("C:\\Profil\\Notes\\Projets\\A", paths)).toBe(true)
  expect(overlapsExclusion("C:\\Profil\\Notes\\ProjetsB", paths)).toBe(false)
  expect(overlapsExclusion("C:\\Profil\\Note", paths)).toBe(false)
})
it("accepte les chemins absolus, les clés longues et les chemins copiés entre guillemets", () => {
  expect(exclusionPath('"C:\\Profiles\\My app\\"')).toBe("c:\\profiles\\my app")
  expect(exclusionPath("HKEY_CURRENT_USER\\Software\\Éditeur")).toBe("hkcu\\software\\éditeur")
  for (const path of ["..", "C:\\", "C:\\D\\..", "\\\\x\\y", "c:\\*", "HKLM"])
    expect(exclusionPath(path)).toBe("")
})
