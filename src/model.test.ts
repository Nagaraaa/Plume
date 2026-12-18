import { it, expect } from "vitest"
import {
  AppInfo,
  battleNetGames,
  uninstallOrder,
  vendorGuide,
  refine,
  formatSize,
  displayDate,
  manualReview,
  selectRange,
  sameInstallation,
  scanMatchesInventory,
  uninstallNotes,
  vanguardNote,
} from "./model"

const riot = (name: string, publisher = "Riot Games, Inc.") => ({
  id: name,
  name,
  publisher,
  kind: "EXE" as const,
})
const vg = riot("Riot Vanguard")
const valorant = riot("VALORANT")
const league = riot("League of Legends")

it("reconnaît Vanguard sans se fier à une correspondance partielle", () => {
  for (const app of [vg, riot(" Riot  Vanguard ", ""), riot("Vanguard", "Riot Games")]) {
    expect(vanguardNote([app], [app])).toContain("redémarrage")
  }
  for (const app of [
    riot("Vanguard", ""),
    riot("Riot Vanguard", "Autre"),
    riot("Vanguard", "Vanguard Group"),
    riot("VALORANT", "Riot Games Tools"),
    riot("League of Legends", ""),
    riot("VALORANT Tracker"),
    riot("Riot Client"),
    { ...vg, kind: "Store" as const },
  ]) {
    expect(vanguardNote([app], [app, vg])).toBe("")
  }
})

it("ne cite que les jeux Riot qui restent hors du lot", () => {
  const all = [vg, valorant, league]
  expect(vanguardNote([vg], all)).toContain("VALORANT et League of Legends")
  expect(vanguardNote([valorant], all)).toContain("Gardez Vanguard pour League of Legends")
  expect(vanguardNote([vg, league], all)).toContain("VALORANT a besoin de Vanguard")
  expect(vanguardNote([vg, league], all)).not.toContain("League of Legends")
  expect(vanguardNote(all, all)).not.toContain("besoin")
  expect(vanguardNote(all, all)).toEqual(vanguardNote([...all].reverse(), all))
  expect(vanguardNote([valorant, league], all)).toContain("Si Vanguard reste installé")
})

const vendorApp = (name: string, publisher: string) => ({
  id: name,
  name,
  publisher,
  kind: "MSI" as const,
})
const creativeCloud = vendorApp("Adobe Creative Cloud", "Adobe Inc.")
const ea = vendorApp("EA app", "Electronic Arts")
const connect = vendorApp("Ubisoft Connect", "Ubisoft")
const photoshop = vendorApp("Adobe Photoshop 2025", "Adobe Inc.")

it("réserve les conseils aux versions de bureau et aux éditeurs attendus", () => {
  for (const [app, id] of [
    [ea, "ea-app"],
    [vendorApp(" EA   app ", "Electronic Arts, Inc."), "ea-app"],
    [connect, "ubisoft-connect"],
    [vendorApp("Ubisoft Connect PC", "Ubisoft Entertainment"), "ubisoft-connect"],
    [photoshop, "adobe-apps"],
    [vendorApp("Adobe Premiere Pro 2024", "Adobe Inc."), "adobe-apps"],
    [vg, "riot-vanguard"],
  ] as const) {
    expect(vendorGuide(app)).toBe(id)
    expect(uninstallNotes([app, app], [app]).map((n) => n.id)).toEqual([id])
    for (const changed of [
      { ...app, kind: "Store" as const },
      { ...app, name: app.name + " Helper" },
      { ...app, publisher: "Autre" },
    ]) expect(vendorGuide(changed)).toBeUndefined()
  }
  for (const name of ["Adobe Acrobat Reader", "Adobe Photoshop Elements 2025", "Adobe Photoshop 2025 Plugin", "Adobe Illustrator CS6"]) {
    expect(vendorGuide(vendorApp(name, "Adobe Inc."))).toBeUndefined()
  }
  expect(vendorGuide(vendorApp("EA SPORTS FC", "Electronic Arts"))).toBeUndefined()
  expect(vendorGuide(vendorApp("Ubisoft Game Launcher", "Ubisoft"))).toBeUndefined()
})

it("place Creative Cloud et Vanguard après les dépendances choisies sans élargir le lot", () => {
  const selected = [creativeCloud, vg, connect, photoshop, league, ea] as AppInfo[]
  expect(uninstallOrder(selected)).toEqual([connect, photoshop, league, ea, creativeCloud, vg])
  expect(uninstallOrder([selected[0], selected[1]])).toEqual([creativeCloud, vg])
  expect(uninstallNotes(selected, selected).map((n) => n.id)).toEqual([
    "riot-vanguard", "adobe-creative-cloud", "ea-app", "ubisoft-connect",
  ])
})
const mcafee = vendorApp("McAfee® Total Protection", "McAfee, LLC")
const norton = vendorApp("Norton 360 Deluxe", "Gen Digital Inc.")
const autocad = vendorApp("Autodesk AutoCAD 2025 - Français (French)", "Autodesk, Inc.")

it("associe à chaque produit son guide et une précaution spécifique", () => {
  for (const [app, id, advice] of [
    [creativeCloud, "adobe-creative-cloud", /synchronisation/],
    [
      vendorApp(" Creative  Cloud Desktop ", "Adobe Systems Incorporated"),
      "adobe-creative-cloud",
      /avant Creative Cloud/,
    ],
    [mcafee, "mcafee-uninstall", /dossiers McAfee/],
    [vendorApp("McAfee LiveSafe", "McAfee, Inc."), "mcafee-uninstall", /redémarrage/],
    [norton, "norton-uninstall", /abonnement/],
    [
      vendorApp("Norton AntiVirus Plus", "NortonLifeLock Inc."),
      "norton-uninstall",
      /Fermez Norton/,
    ],
    [autocad, "autodesk-uninstall", /matériaux/],
    [
      vendorApp("Autodesk Material Library 2023", "Autodesk"),
      "autodesk-uninstall",
      /matériaux/,
    ],
  ] as const) {
    const notes = uninstallNotes([app], [app])
    expect(notes).toHaveLength(1)
    expect(notes[0].id).toBe(id)
    expect(notes[0].text).toMatch(advice)
    for (const other of [
      { ...app, publisher: "" },
      { ...app, publisher: app.publisher + " Tools" },
      { ...app, kind: "Store" as const },
      { ...app, name: app.name + " Update" },
    ]) {
      expect(uninstallNotes([other], [app])).toEqual([])
    }
  }
})

it("ignore les produits voisins, extensions, utilitaires et associations incohérentes", () => {
  for (const app of [
    vendorApp("Adobe Acrobat Reader", creativeCloud.publisher),
    vendorApp("Adobe Creative Cloud Libraries", creativeCloud.publisher),
    vendorApp("McAfee WebAdvisor", mcafee.publisher),
    vendorApp("McAfee Agent", mcafee.publisher),
    vendorApp("Norton Private Browser", norton.publisher),
    vendorApp("Norton Family", norton.publisher),
    vendorApp("Autodesk Access", autocad.publisher),
    vendorApp("Autodesk AutoCAD 2025 Language Pack", autocad.publisher),
    vendorApp("Norton 360", mcafee.publisher),
  ]) {
    expect(uninstallNotes([app], [app])).toEqual([])
  }
})

it("résume un lot par famille sans modifier les dépendances Riot", () => {
  const queue = [
    norton,
    vg,
    mcafee,
    creativeCloud,
    autocad,
    vendorApp("Autodesk Revit 2026", "Autodesk Inc."),
    vendorApp("McAfee LiveSafe", "McAfee LLC"),
  ]
  const catalog = [...queue, league, valorant]
  const notes = uninstallNotes(queue, catalog)
  expect(notes.map((n) => n.label)).toEqual([
    "Guide Riot",
    "Guide Adobe",
    "Guide McAfee",
    "Guide Norton",
    "Guide Autodesk",
  ])
  expect(notes[0].text).toBe(vanguardNote(queue, catalog))
  expect(uninstallNotes([...queue].reverse(), catalog)).toEqual(notes)
  expect(uninstallNotes([], catalog)).toEqual([])
})

const apps = [
  { name: "Éditeur 10", publisher: "Alpha", kind: "Store", version: "2", bytes: 1056 },
  { name: "Éditeur 2", publisher: "Alpha", kind: "MSI", version: "3", bytes: 9 },
  { name: "Beta", publisher: "Nord", kind: "EXE", version: "10", bytes: 0 },
] as AppInfo[]
it("réserve les guides Blizzard aux jeux identifiés sans ajouter de cible", () => {
  const launcher: AppInfo = { ...apps[2], id: "l", blizzard: "launcher" }
  const retail: AppInfo = { ...apps[2], id: "r", blizzard: "wow" }
  const classic: AppInfo = { ...apps[2], id: "c", blizzard: "classicEra" }
  const other = { ...apps[2], id: "o", name: "World of Warcraft" }
  const all = [launcher, retail, other, classic]
  expect(battleNetGames([launcher], all)).toEqual([retail, classic])
  expect(battleNetGames([other], all)).toEqual([])
  expect(battleNetGames([retail], all)).toEqual([retail])
  expect(battleNetGames([launcher], [...all, { ...retail, id: "r2" }])).toEqual([classic])
  expect(battleNetGames([launcher], [launcher, { ...classic, protected: true }])).toEqual([])
  expect(uninstallOrder([launcher])).toEqual([launcher])
  expect(uninstallOrder([launcher, other])).toEqual([launcher, other])
  expect(uninstallOrder(all)).toEqual([retail, other, classic, launcher])
  expect(all[0]).toBe(launcher)
})
it("ne reporte pas la sélection sur une autre installation après actualisation", () => {
  const before = { ...apps[2], id: "desktop:1", protected: false }
  expect(sameInstallation(before, { ...before, bytes: 42, comments: "Note" })).toBe(true)
  expect(sameInstallation(before, undefined)).toBe(false)
  for (const change of [
    { name: "Beta Pro" },
    { id: "desktop:2" },
    { version: "11" },
    { protected: true },
    { uninstall: "changed" },
    { location: "changed" },
    { publisher: "Autre" },
    { shared: "Suite" },
    { when: "2026-12-10" },
    { missing: true },
  ]) {
    expect(sameInstallation(before, { ...before, ...change })).toBe(false)
  }
})
it("refuse la réutilisation d’une fiche retirée, y compris une mise à jour Store", () => {
  const removed = { ...apps[0], id: "store:1", family: "sample" }
  expect(scanMatchesInventory(removed, [removed], false)).toBe(true)
  expect(scanMatchesInventory(removed, [], false)).toBe(false)
  expect(scanMatchesInventory(removed, [], true)).toBe(true)
  for (const replacement of [
    { ...removed, name: "Autre", family: "" },
    { ...removed, id: "store:2", name: "Autre" },
    { ...removed, id: "store:3", name: removed.name.toUpperCase(), family: "" },
  ]) {
    expect(scanMatchesInventory(removed, [replacement], true)).toBe(false)
  }
})
it("recherche sur plusieurs champs, sans accents", () =>
  expect(refine(apps, "alpha editeur", 0, "name", false).map((a) => a.name)).toEqual([
    "Éditeur 2",
    "Éditeur 10",
  ]))
it("cible un champ et accepte les champs facultatifs absents", () => {
  const app = {
    ...apps[2],
    website: "exemple.org",
    comments: "Édition familiale",
    location: "C:\\Logiciels\\Beta",
  }
  const list = [...apps.slice(0, 2), app]
  expect(refine(list, "alpha", 0, "name", false, "all", "name")).toEqual([])
  expect(refine(list, "nord", 0, "name", false, "all", "publisher")).toEqual([app])
  expect(refine(list, "edition", 0, "name", false, "all", "comments")).toEqual([app])
  expect(refine(list, "exemple.org", 0, "name", false, "all", "website")).toEqual([app])
  expect(refine(list, "logiciels", 0, "name", false, "all", "location")).toEqual([app])
})
it("sépare les paquets Store", () =>
  expect(refine(apps, "", 2, "name", false)).toEqual([apps[0]]))
it("combine l’état, la source et la recherche sans confondre protection et absence", () => {
  const protectedApp = { ...apps[0], protected: true }
  const missing = { ...apps[1], protected: true, missing: true }
  const shared = { ...apps[2], shared: "Suite" }
  const all = [protectedApp, missing, shared]
  expect(refine(all, "", 0, "name", false, "protected")).toEqual([protectedApp])
  expect(refine(all, "alpha", 1, "name", false, "missing")).toEqual([missing])
  expect(refine(all, "alpha", 2, "name", false, "missing")).toEqual([])
  expect(refine(all, "", 0, "name", false, "removable")).toEqual([shared])
  expect(refine(all, "beta", 1, "name", false, "shared")).toEqual([shared])
})
it("étend et réduit la sélection dans les deux sens en ignorant les lignes protégées", () => {
  const rows = ["a", "b", "c", "d", "e"].map((id) => ({
    ...apps[2],
    id,
    protected: id === "b",
  }))
  expect(selectRange(rows, ["a", "e"], "a", "d")).toEqual(["a", "e", "c", "d"])
  expect(selectRange(rows, ["d"], "d", "a")).toEqual(["d", "a", "c"])
  expect(selectRange(rows, ["c", "d", "e"], "a", "d")).toEqual(["e"])
  expect(selectRange(rows, ["d"], "d", "b")).toEqual(["d"])
  expect(selectRange(rows, [], "filtered", "d")).toEqual(["d"])
})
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

it("first run follows the Windows locale while old profiles stay in French", () => {
  expect(preferenceData(null, "fr-BE").language).toBe("fr")
  expect(preferenceData(null, "FR-ca").language).toBe("fr")
  expect(preferenceData(null, "en-GB").language).toBe("en")
  expect(preferenceData(null, "de-DE").language).toBe("en")
  expect(preferenceData('{"theme":"light"}', "en-GB").language).toBe("fr")
  expect(preferenceData('{"language":"other"}', "en-US").language).toBe("fr")
})

it("a saved language overrides the system without changing other preferences", () => {
  const prefs = preferenceData(
    '{"language":"en","dense":true,"mode":"deep","ignored":["C:\\\\Keep"]}',
    "fr-BE",
  )
  expect(prefs.language).toBe("en")
  expect(prefs.ignored).toEqual(["c:\\keep"])
  expect(prefs.mode).toBe("deep")
  expect(prefs.dense).toBe(true)
  expect(preferenceData(JSON.stringify({ ...prefs, language: "fr" }), "en-US")).toEqual({
    ...prefs,
    language: "fr",
  })
})

it("localizes display dates and sizes without parsing arbitrary text", () => {
  expect(displayDate("2026-12-14", "fr")).toBe("14/12/2026")
  expect(displayDate("2026-12-14", "en")).toBe("12/14/2026")
  expect(displayDate("14/12/2026 10:11:12", "en")).toBe("12/14/2026 10:11:12")
  expect(displayDate("14/12/2026 10:11", "fr")).toBe("14/12/2026 10:11")
  expect(displayDate("not-a-date", "en")).toBe("not-a-date")
  expect(formatSize(1572864, "fr")).toBe("1,5 Mo")
  expect(formatSize(1572864, "en")).toBe("1.5 MB")
})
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
