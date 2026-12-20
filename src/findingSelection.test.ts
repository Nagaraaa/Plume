import { describe, expect, it } from "vitest"
import { afterRemoval, availableItems, canRecycle, directGroups, findingSelection } from "./findingSelection"
import type { Finding } from "./model"
import { keptLabel, lockedReason } from "./findingReason"
import { locales } from "./i18n"

function row(id: string, extra: Partial<Finding> = {}): Finding {
  return {
    id,
    name: id,
    path: "C:\\Sample\\" + id,
    category: "Dossier",
    bytes: 42,
    partial: false,
    movable: true,
    modified: 0,
    note: "",
    date: "",
    ...extra,
  }
}

const files = ["A","B","C"].map(id => row(id, { category: "Temporaire" }))
const bulk = { bulk: true, hash: "9".repeat(64) }
const registry = row("R", { category: "Registre", path: "HKCU\\Software\\Demo" })
const items = [...files, registry]
const profile = row("profile", { reviewed: true })
const machine = row("machine", { reviewed: true, systemBin: true })
const mixedScan = [files[0], profile, files[1], machine, files[2]]

describe("scan result selection", () => {
  it("only offers verified individual history values and never their shared key", () => {
    const root = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\UFH\\SHC"
    const slot = row("link", { path: root + " [3]", category: "Registre",
      digest: "hkcu-value-v1:" + "1".repeat(64), note: "Historique du raccourci" })
    const badge = row("badge", { ...slot, id: "badge", note: "Historique des notifications",
      path: "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FeatureUsage\\AppBadgeUpdated [{6D809377-6AF0-444B-8957-A3773F02200E}\\Reader\\Reader.exe]" })
    const locked = [{ ...slot, path: root }, { ...slot, digest: "" }, { ...slot, partial: true },
      { ...slot, path: root + " [4294967296]" },
      { ...badge, path: badge.path.replace("Reader\\", "Reader\\..\\") },
      { ...slot, path: root + " [3a]" }, { ...badge, path: root + " [0]" }]
    const rows = [slot, badge, ...locked]
    expect(directGroups(rows, [], "Reader")).toEqual({ regular: [], individual: [slot, badge], locked })
    expect(findingSelection(availableItems(rows, [], false), rows, []).regular).toEqual([])
    expect(canRecycle([slot])).toBe(false)
    expect(availableItems(rows, [], false, true)).toEqual([])
  })
  const product = "Cobalt Atlas"
  const hash = "b".repeat(64)
  const low = row("low", {
    name: product,
    path: "C:\\Users\\LabUser\\AppData\\LocalLow\\" + product,
    note: "Cache local vérifié",
    digest: "profile-v1:" + hash,
  })
  const data = row("data", {
    name: product,
    path: "C:\\ProgramData\\" + product,
    note: "Dossier de l’application · autorisation Windows",
    digest: "machine-data-v1:" + hash + ":" + "c".repeat(64) + ":Iris Soft",
    modified: 123,
  })

  it("requires individual selection for verified LocalLow and machine data, never recycling", () => {
    const folders = [low, data]
    const rows = [files[0], ...folders, files[1]]
    const eligible = availableItems(rows, [], false)
    const selection = findingSelection(eligible, rows, [])
    expect(directGroups(folders, [], product, folders.map((f) => f.id))).toEqual({
      regular: [], individual: folders, locked: [],
    })
    expect(selection.individual).toEqual(folders)
    expect(selection.toggleVisible()).toEqual(["A", "B"])
    expect(findingSelection(eligible, rows, ["A"]).toggleRow("B", "A")).toEqual(["A", "B"])
    for (const f of folders) {
      expect(selection.toggleRow(f.id, "A")).toEqual([])
      expect(selection.toggleRow(f.id)).toEqual([f.id])
      expect(canRecycle([files[0], f])).toBe(false)
      expect(availableItems([f], [f.path], false)).toEqual([])
      expect(availableItems([f], [], false, true)).toEqual([])
      const saved = { ...f, movable: false, restoreOnly: true }
      expect(availableItems([saved], [], true)).toEqual([saved])
    }
  })

  it("only locks the folder whose settings were actually removed", () => {
    const user = row("user", { category: "Registre", path: "HKCU\\Software\\Iris Soft\\" + product,
      name: product, note: "Réglages du cache" })
    const machine = row("pc", { category: "Registre", path: "HKLM\\Software\\Iris Soft\\" + product,
      name: product, note: "Clé de l’application vérifiée", digest: hash })
    const rows = [low, data, user, machine]
    expect(directGroups(rows, [], product).individual).toEqual(rows)
    expect(afterRemoval(rows, new Set())).toEqual(rows)
    for (const [key, folder, other] of [[user, low, data], [machine, data, low]]) {
      const left = afterRemoval(rows, new Set([key.id]))
      const group = directGroups(left, [], product)
      expect(group.locked.map((r) => r.id)).toEqual([folder.id])
      expect(group.individual).toContain(other)
      expect(lockedReason(group.locked[0], {ignored:[]}, locales.fr)).toContain("retiré")
    }
  })

  it("keeps corroborated caches and an obsolete path out of bulk removal", () => {
    const copy = { ...low, id:"copy", note:"Copie des préférences" }
    const temp = { ...low, id:"temp", note:"Cache temporaire vérifié",
      path: low.path.replace("\\LocalLow\\", "\\Local\\Temp\\") }
    const ref = row("alias", {name: "Reference42", category: "Registre",
      path:"HKCU\\Software\\Iris Soft\\Reference42", note:"Ancien chemin d’installation",
      digest:"hkcu-alias-v1:" + hash + ":" + hash})
    const extra = [copy,temp,ref]
    for (const [note, locked] of [
      ["Cache de l’application", ["copy", "temp"]],
      ["Préférences de l’application", ["copy"]],
    ] as const) {
      const source = { ...low, id: "source", note }
      const left = afterRemoval([...extra, source], new Set([source.id]))
      const group = directGroups(left, [], product)
      expect(group.locked.map((item) => item.id)).toEqual(locked)
      expect(lockedReason(group.locked[0], {ignored:[]}, locales.fr)).toContain("vérifier")
    }
    const rows = [files[0],...extra,files[1]]
    const available = availableItems(rows,[],false)
    expect(directGroups(extra,[],product)).toEqual({regular:[],individual:extra,locked:[]})
    expect(findingSelection(available,rows,[]).toggleVisible()).toEqual(["A","B"])
    expect(findingSelection(available,rows,["A"]).toggleRow("B","A")).toEqual(["A","B"])
    expect(availableItems(extra,[],false,true)).toEqual([])
    expect(availableItems(extra.map(x=>({...x,restoreOnly:true})),[],true)).toHaveLength(3)
    for (const f of extra) {
      expect(canRecycle([f])).toBe(false)
      expect(availableItems([{...f,digest:""}],[],false)).toEqual([])
    }
    for (const f of [{...copy,path:temp.path},{...temp,path:copy.path},
      {...ref,digest:"hkcu-alias-v1:"+hash},{...ref,path:ref.path.replace("HKCU","HKLM")},
      {...ref,path:ref.path+"\\Other"},{...ref,name:"Shared"}]) {
      expect(availableItems([f],[],false)).toEqual([])
    }
  })

  it("rejects mismatched or incomplete cache and machine folder proof", () => {
    const denied = [
      ...[low, data].flatMap((f) => [
        { ...f, movable: false }, { ...f, restoreOnly: true }, { ...f, partial: true },
        { ...f, reviewed: true }, { ...f, systemBin: true }, { ...f, digest: "" },
        { ...f, note: "Cache de l’application" }, { ...f, name: "Beta" },
        { ...f, category: "Emplacement" }, { ...f, path: f.path + "\\Beta" },
      ]),
      { ...low, path: low.path.replace("LocalLow", "Local") },
      { ...low, path: low.path.replace("LabUser", "..") },
      { ...low, digest: data.digest },
      { ...data, digest: low.digest },
      { ...data, modified: 0 },
      { ...data, path: data.path.replace("ProgramData", "Program Files") },
      { ...data, path: data.path.replace("ProgramData", "ProgramData\\Iris Soft") },
      ...[hash, hash + ":bad:Iris Soft", hash + ":" + hash + ":", hash + ":" + hash + ":A:B",
        hash + ":" + hash.toUpperCase() + ":Iris Soft", hash + ":" + hash + ":..\\Beta",
      ].map((fields) => ({ ...data, digest: "machine-data-v1:" + fields })),
    ]
    expect(availableItems(denied, [], false)).toEqual([])
    expect(directGroups(denied, [], product).locked).toEqual(denied)
  })

  it("only allows the verified 7-Zip root, individually, never its parent or its children", () => {
    const root = row("zip", {
      name: "7-Zip", category: "Registre", path: "HKCU\\Software\\7-Zip",
      digest: "hkcu-tree-v1:" + "b".repeat(64), bytes: 0,
    })
    const denied = [
      { ...root, name: "FM", path: root.path + "\\FM" },
      { ...root, name: "Software", path: "HKCU\\Software" },
      { ...root, path: "HKLM\\Software\\7-Zip" },
      { ...root, name: "7-Zip Beta" },
      { ...root, digest: "" },
      { ...root, digest: "hkcu-tree-v1:invalid" },
    ]
    expect(directGroups([root, ...denied], [], "7-Zip 26.06 (x64)")).toEqual({
      regular: [], individual: [root], locked: denied,
    })
    expect(findingSelection([root], [root], []).toggleVisible()).toEqual([])
  })

  it("keeps recognized roaming profiles out of select all and requires their receipt digest", () => {
    for (const [label, name] of [
      ["Notepad++ (64-bit x64)", "Notepad++"],
      ["KeePass Password Safe 2.62", "KeePass"],
      ["VLC media player", "vlc"],
      ["Greenshot 1.3.328", "Greenshot"],
    ]) {
      const prefs = row(name, {
        path: "C:\\Users\\LabUser\\AppData\\Roaming\\" + name,
        note: "Préférences de l’application", digest: "profile-v1:" + hash,
      })
      const rows = [files[0], prefs]
      const selection = findingSelection(rows, rows, [])
      expect(selection.toggleVisible()).toEqual([files[0].id])
      expect(selection.toggleRow(name)).toEqual([name])
      expect(selection.toggleRow(name, files[0].id)).toEqual([])
      expect(directGroups([prefs], [], label).individual).toEqual([prefs])
      expect(canRecycle([prefs])).toBe(false)
      for (const change of [{ digest: "" }, { digest: "profile-v1:bad" }, { partial: true }]) {
        const invalid = { ...prefs, ...change }
        expect(availableItems([invalid], [], false)).toEqual([])
        expect(directGroups([invalid], [], label).locked).toEqual([invalid])
      }
    }
  })

  it("only offers verified app logs, playlists and empty profiles in their own locations", () => {
    for (const [name, area, note] of [
      ["Greenshot", "Local", "Journal de l’application"],
      ["MPC-HC", "Roaming", "Liste de lecture de l’application"],
      ["HeidiSQL", "Roaming", "Dossier de profil vide"],
    ]) {
      const verified = row(name, { path: "C:\\Users\\LabUser\\AppData\\" + area + "\\" + name,
        note, digest: "profile-v1:" + hash })
      const invalid = [
        { ...verified, digest: "" }, { ...verified, partial: true },
        { ...verified, path: verified.path.replace(area, "Shared") },
        { ...verified, path: verified.path + " Beta", name: name + " Beta" },
      ]
      expect(directGroups([verified, ...invalid], [], name)).toEqual({
        regular: [], individual: [verified], locked: invalid,
      })
      expect(findingSelection([verified], [verified], []).toggleVisible()).toEqual([])
      expect(canRecycle([verified])).toBe(false)
    }
  })

  it("checks the receipt for HeidiSQL and keeps sibling and shared entries locked", () => {
    const key = row("HeidiSQL", { category: "Registre", path: "HKCU\\Software\\HeidiSQL",
      digest: "hkcu-tree-v1:" + hash, bytes: 0 })
    const denied = [{ ...key, digest: "" }, { ...key, name: "HeidiSQL Beta" },
      { ...key, name: "Shared", path: key.path + "\\Shared" }]
    expect(directGroups([key, ...denied], [], "HeidiSQL 12")).toEqual({
      regular: [], individual: [key], locked: denied,
    })
    expect(findingSelection([key], [key], []).toggleVisible()).toEqual([])
  })

  it("keeps settings and verified installation folders out of select all and shift ranges", () => {
    const digest = "profile-v1:" + "a".repeat(64)
    const profile = "C:\\Local\\SumatraPDF\\"
    const cache = row("cache", { name: "sumatrapdfcache", path: profile + "sumatrapdfcache",
      note: "Cache de miniatures", safety: bulk, digest })
    const settings = row("prefs", { name: "SumatraPDF-settings.txt",
      path: profile + "SumatraPDF-settings.txt", category: "Réglages",
      note: "Préférences de l’application", digest })
    const folder = row("SumatraPDF", { path: "C:\\Local\\Programs\\SumatraPDF", digest, note: "Dossier d’installation vérifié" })
    const rows = [settings, cache, folder]
    const selection = findingSelection(rows, rows, [])
    expect(selection.toggleVisible()).toEqual([cache.id])
    expect(selection.toggleRow(settings.id, cache.id)).toEqual([])
    expect(selection.toggleRow(folder.id)).toEqual([folder.id])
    expect(directGroups(rows, [], "SumatraPDF")).toEqual({
      regular: [cache], individual: [settings, folder], locked: [],
    })
    for (const f of rows) {
      expect(canRecycle([f])).toBe(false)
      expect(availableItems([f], [], true)).toEqual([f])
      expect(availableItems([f], [f.path], false)).toEqual([])
      expect(availableItems([{ ...f, digest: "profile-v1:bad" }], [], false)).toEqual([])
      expect(availableItems([{ ...f, partial: true }], [], false)).toEqual([])
    }
    expect(availableItems([{ ...settings, digest: "" }], [], false)).toEqual([])
    expect(directGroups(rows, [profile], "SumatraPDF").regular).toEqual([])
  })

  it("only accepts explicit choices for verified user subtrees, in either results view", () => {
    const tree = row("tree", {
      name: "Opale Atlas",
      path: "HKCU\\Software\\Opale Lab\\Opale Atlas",
      category: "Registre",
      digest: "hkcu-tree-v1:" + "a".repeat(64),
      bytes: 0,
    })
    const rows = [files[0], tree]
    const visible = availableItems(rows, [], false)
    expect(directGroups([tree], [], tree.name).individual).toEqual([tree])
    expect(directGroups([tree], [], tree.name).regular).toEqual([])
    const selection = findingSelection(visible, visible, [])
    expect(selection.toggleVisible()).toEqual(["A"])
    expect(selection.toggleRow(tree.id, "A")).toEqual([])
    expect(selection.toggleRow(tree.id)).toEqual([tree.id])
    expect(canRecycle([tree])).toBe(false)
    expect(availableItems([tree], [], true)).toEqual([tree])
    expect(availableItems([tree], [], false, true)).toEqual([])
    for (const change of [
      { path: "HKCU\\Software\\Opale Lab" },
      { path: tree.path + " Beta" },
      { digest: "hkcu-tree-v1:invalid" },
      { movable: false },
      { reviewed: true },
      { partial: true },
    ]) {
      expect(availableItems([{ ...tree, ...change }], [], false)).toEqual([])
    }
  })

  it("only selects actionable rows present in the current scan", () => {
    const rows = [
      ...items,
      row("protected", { movable: false }),
      row("shared", { category: "Valeur de registre" }),
      row("system", { category: "Référence système" }),
    ]
    const available = availableItems(rows, ["c:\\sample\\a\\data"], false)
    expect(available.map((f) => f.id)).toEqual(["B", "C", "R"])
    const stale = findingSelection(available, available, [
      "A",
      "B",
      "B",
      "old",
      "protected",
      "shared",
    ])
    expect(stale.chosen).toEqual([files[1]])
    expect(stale.mixed).toBe(true)
    expect(stale.toggleVisible()).toEqual(["B", "C"])
    expect(availableItems(rows, [], false, true)).toEqual([])
  })

  it("keeps the selection across filters and requires all chosen items to be visible before acting", () => {
    const filtered = findingSelection(items, [registry], ["A"])
    expect(filtered.hidden).toBe(1)
    expect(filtered.canAct).toBe(false)
    expect(filtered.mixed).toBe(false)
    expect(filtered.toggleVisible()).toEqual(["A"])
    const both = filtered.toggleRow(registry.id)
    expect(both).toEqual(["A", "R"])
    const after = findingSelection(items, [registry], both)
    expect(after.all).toBe(false)
    expect(after.canAct).toBe(false)
    expect(after.toggleRow(registry.id)).toEqual(["A"])
    const reset = findingSelection(items, items, both)
    expect(reset.canAct).toBe(true)
    expect(reset.hidden).toBe(0)
    expect(reset.chosen).toEqual([files[0], registry])
  })

  it("never acts on empty results and does not lose hidden selections", () => {
    const empty = findingSelection(items, [], ["C"])
    expect(empty.all).toBe(false)
    expect(empty.hidden).toBe(1)
    expect(empty.toggleVisible()).toEqual(["C"])
    expect(empty.canAct).toBe(false)
    expect(findingSelection(items, items, []).canAct).toBe(false)
  })

  it("applies shift selection only inside the visible range, in either direction", () => {
    const visible = [files[0], files[2], registry]
    const range = findingSelection(items, visible, ["R"])
    expect(range.toggleRow("A", "R")).toEqual(["R", "A"])
    expect(findingSelection(items, visible, ["C"]).toggleRow("A", "C")).toEqual(["C","A"])
    const clear = findingSelection(items, visible, ["B", "C", "R"])
    expect(clear.toggleRow("R", "A")).toEqual(["B","C","R"])
    expect(clear.toggleRow("C","A")).toEqual(["B","R"])
    expect(clear.toggleRow("C", "missing")).toEqual(["B", "R"])
    expect(clear.toggleRow("missing")).toEqual(["B", "C", "R"])
  })

  it("keeps review rows out of both select all and shift ranges", () => {
    const scan = findingSelection(mixedScan, mixedScan, ["A"])
    expect(scan.regular).toEqual(files)
    expect(scan.reviewed).toEqual([profile, machine])
    expect(scan.toggleVisible()).toEqual(["A", "B", "C"])
    expect(scan.toggleRow("C", "A")).toEqual(["A", "B", "C"])
    expect(scan.toggleRow("machine", "A")).toEqual(["A"])
    expect(scan.toggleRow("profile", null)).toEqual(["A"])
    const checked = findingSelection(mixedScan, mixedScan, ["A", "B", "C", "profile"])
    expect(checked.all).toBe(true)
    expect(checked.allReviewed).toBe(false)
    expect(checked.toggleVisible()).toEqual(["profile"])
    expect(checked.toggleRow("profile", "C")).toEqual(["A", "profile", "B", "C"])
  })

  it("requires an explicit choice for each review row", () => {
    const empty = findingSelection(mixedScan, mixedScan, [])
    const one = findingSelection(mixedScan, mixedScan, empty.toggleRow("machine"))
    expect(one.chosen).toEqual([machine])
    expect(one.mixed).toBe(false)
    expect(one.canAct).toBe(true)
    expect(one.toggleRow("machine")).toEqual([])
    const both = findingSelection(mixedScan, mixedScan, one.toggleRow(profile.id))
    expect(both.chosen).toEqual([profile, machine])
    expect(both.allReviewed).toBe(true)
    expect(both.toggleRow(profile.id)).toEqual(["machine"])
    const filtered = findingSelection(mixedScan, [profile], ["A", "machine"])
    expect(filtered.toggleVisible()).toEqual(["A", "machine"])
    expect(filtered.toggleRow(profile.id)).toEqual(["A", "machine", "profile"])
    expect(filtered.hidden).toBe(2)
    expect(filtered.canAct).toBe(false)
    const profileOnly = findingSelection(mixedScan, [profile], filtered.toggleRow(profile.id))
    expect(profileOnly.allReviewed).toBe(true)
    expect(profileOnly.toggleRow(profile.id)).toEqual(["A", "machine"])
    expect(profileOnly.canAct).toBe(false)
  })

  it("cannot turn a locked, excluded or preview item into an actionable one", () => {
    const blocked = [
      row("locked", { reviewed: true, movable: false }),
      row("ignored", { reviewed: true }),
      row("system", { reviewed: true, category: "Référence système" }),
      row("shared", { reviewed: true, category: "Valeur de registre" }),
    ]
    const rows = [...blocked, profile]
    const allowed = availableItems(rows, ["c:\\sample\\ignored"], false)
    expect(allowed).toEqual([profile])
    const selection = findingSelection(
      allowed,
      rows,
      blocked.map((f) => f.id),
    )
    expect(selection.canAct).toBe(false)
    expect(selection.toggleRow("locked")).toEqual([])
    expect(selection.toggleRow("profile")).toEqual(["profile"])
    expect(availableItems(rows, [], false, true)).toEqual([])
  })

  it("never includes a Windows Recycle Bin entry in ordinary bulk selection", () => {
    const binOnly = row("bin", { systemBin: true })
    const scan = findingSelection([binOnly], [binOnly], [])
    expect(scan.regular).toEqual([])
    expect(scan.toggleVisible()).toEqual([])
    expect(scan.toggleRow("bin", null)).toEqual([])
    expect(scan.toggleRow("bin")).toEqual(["bin"])
  })

  it("blocks partial results, unsupported keys and inconsistent Windows actions even on a single row", () => {
    const blocked = [
      { ...registry, path: "HKLM\\Software\\Demo" },
      { ...registry, reviewed: true, systemBin: true },
      row("partial", { partial: true }),
      row("vault", { restoreOnly: true }),
      row("unverified", { systemBin: true }),
    ]
    expect(availableItems(blocked, [], false)).toEqual([])
    expect(availableItems([machine, registry], [], true)).toEqual([registry])
    expect(availableItems([machine, registry], [], false)).toEqual([machine, registry])
  })

  it("keeps quarantine restore separate from recycling", () => {
    const program = row("P", { category: "Programme local" })
    const retained = row("D", { restoreOnly: true })
    const vaulted = [program, retained, registry, ...files]
    expect(availableItems(vaulted, ["c:\\sample"], true)).toEqual(vaulted)
    for (const blocked of [program, retained, registry]) {
      expect(canRecycle([files[0], blocked])).toBe(false)
    }
    expect(canRecycle([])).toBe(false)
    expect(canRecycle([...files, { ...program, digest: "example" }])).toBe(true)
  })
})

describe("machine registry keys", () => {
  const key = row("machineKey", {
    category: "Registre",
    path: "HKLM\\Software\\Boreal\\Boreal Notes",
    digest: "0A".repeat(32),
    note: "Clé de l’application vérifiée",
  })
  const elevated = {
    ...key,
    id: "machineKeyAdmin",
    path: "HKLM\\Software\\Boreal\\Boreal Notes Pro",
    note: "Clé de l’application vérifiée · autorisation Windows",
  }
  const keys = [key, elevated]

  it("keeps verified WOW settings and the Notepad++ language key out of select all", () => {
    const root = "HKLM\\Software\\WOW6432Node\\"
    const wow = { ...elevated, name: "Boreal Notes", path: root + "Boreal\\Boreal Notes", modified: 42, bytes: 0 }
    const language = { ...wow, id: "npp", name: "Notepad++", path: root + "Notepad++" }
    const valid = [wow, language]
    const locked = [
      { ...wow, modified: 0 },
      { ...wow, path: root + "Boreal\\Boreal Notes\\Options" },
      { ...wow, path: root + wow.name },
      { ...wow, path: root + "WOW6432Node\\" + wow.name },
      { ...language, path: "HKLM\\Software\\Notepad++" },
      { ...language, name: "Notepad++ Beta" },
      { ...language, digest: "" },
      { ...language, partial: true },
      { ...language, movable: false },
    ].map((item, index) => ({ ...item, id: "kept" + index }))
    const scan = [...locked, ...valid]
    expect(availableItems(scan, [], false)).toEqual(valid)
    expect(directGroups(scan, [], "Notepad++").individual).toEqual(valid)
    expect(findingSelection(valid, scan, []).toggleVisible()).toEqual([])
    expect(findingSelection(valid, scan, []).toggleRow(language.id)).toEqual([language.id])
  })

  it("only accepts the two verified forms with a complete native proof", () => {
    const locked = [
      { ...key, note: "Propriétaire de la clé non confirmé" },
      { ...key, note: "Clé de l’application vérifiée · lecture seule" },
      { ...key, note: "Nom exact" },
      { ...key, digest: undefined },
      { ...key, digest: "1".repeat(63) },
      { ...key, digest: "g".repeat(64) },
      { ...key, movable: false },
      { ...key, partial: true },
      { ...key, restoreOnly: true },
      { ...key, reviewed: true },
      { ...key, systemBin: true },
      { ...key, category: "Valeur de registre" },
      { ...key, category: "Dossier" },
      { ...key, path: "HKLM\\System\\Boreal\\Boreal Notes" },
      { ...key, path: "HKLM\\Software\\Boreal Notes" },
      { ...key, path: "HKLM\\Software\\WOW6432Node\\Boreal Notes" },
      { ...elevated, path: "HKLM\\Software\\WOW6432Node\\Boreal\\Boreal Notes" },
      { ...key, path: "HKLM\\Software\\\\Boreal Notes" },
      { ...key, path: key.path + "\\Settings" },
    ].map((item, index) => ({ ...item, id: "locked" + index }))
    const scan = [...locked, ...keys]
    expect(availableItems(scan, [], false)).toEqual(keys)
    expect(availableItems(scan, [], false, true)).toEqual([])
    expect(availableItems(scan, ["hklm\\software"], false)).toEqual([])
    expect(directGroups(scan, [], "Boreal Notes")).toEqual({
      regular: [],
      individual: keys,
      locked,
    })
  })

  it("excludes machine keys from all group and shift selections but allows a mixed choice", () => {
    const scan = [files[0], key, profile, elevated, files[1]]
    const selection = findingSelection(scan, scan, ["A"])
    expect(selection.individual).toEqual(keys)
    expect(selection.toggleVisible()).toEqual(["A", "B"])
    expect(selection.toggleRow("profile")).toEqual(["A", "profile"])
    expect(selection.toggleRow("B", "A")).toEqual(["A", "B"])
    expect(selection.toggleRow(key.id, "A")).toEqual(["A"])
    expect(selection.toggleRow(elevated.id, null)).toEqual(["A"])
    const marked = selection.toggleRow(key.id)
    expect(marked).toEqual(["A", key.id])
    const mixed = findingSelection(scan, scan, marked)
    expect(mixed.toggleVisible()).toEqual(["A", key.id, "B"])
    expect(mixed.toggleRow(key.id)).toEqual(["A"])
    expect(mixed.canAct).toBe(true)
    expect(findingSelection(scan, files, marked).canAct).toBe(false)
  })

  it("allows normal recovery, never recycling", () => {
    const vault = keys.map((f) => ({ ...f, restoreOnly: true, movable: false, note: "" }))
    const available = availableItems(vault, [], true)
    expect(available).toEqual(vault)
    expect(findingSelection(available, vault, [], true).toggleVisible()).toEqual([
      key.id,
      elevated.id,
    ])
    expect(canRecycle([files[0], ...keys])).toBe(false)
    expect(canRecycle(vault)).toBe(false)
  })

  it("explains an unproven owner separately from an unsupported key", () => {
    const unknown = { ...key, movable: false, note: "Propriétaire de la clé non confirmé" }
    expect(lockedReason(unknown, { ignored: [] }, locales.fr)).toContain("à quelle application")
    expect(lockedReason(unknown, { ignored: [] }, locales.en)).toContain("which app owns")
    expect(locales.en.term(key.note)).toBe("Verified app key")
    expect(locales.en.term(elevated.note)).toBe("Verified app key · Windows permission required")
    expect(locales.en.term(unknown.note)).toBe("Unconfirmed key owner")
  })
})

describe("application shortcuts", () => {
  const link = row("link", {
    category: "Raccourci",
    path: "C:\\Profile\\Desktop\\Read now.LNK",
    note: "Raccourci vérifié",
    digest: "0A".repeat(32),
  })
  const match = "Cible liée à l’application · lecture seule"

  it("only offers a complete, verified link in both views", () => {
    const locked = [
      { ...link, id: "target", note: match, movable: false },
      { ...link, id: "conflict", note: match },
      { ...link, id: "missing", digest: undefined },
      { ...link, id: "short", digest: "a".repeat(63) },
      { ...link, id: "invalid", digest: "z".repeat(64) },
      { ...link, id: "wrong", path: link.path + ".exe" },
      { ...link, id: "protected", movable: false },
      { ...link, id: "review", reviewed: true },
      { ...link, id: "bin", systemBin: true },
      { ...link, id: "partial", partial: true },
      { ...link, id: "saved", restoreOnly: true },
    ]
    const scan = [...locked, link]
    const eligible = availableItems(scan, [], false)
    expect(eligible).toEqual([link])
    expect(directGroups(scan, [], "Aster Reader")).toEqual({
      regular: [],
      individual: [link],
      locked,
    })
    expect(findingSelection(eligible, scan, ["target"]).toggleVisible()).toEqual([])
    expect(availableItems(scan, ["c:\\profile"], false)).toEqual([])
    expect(availableItems(scan, [], false, true)).toEqual([])
  })

  it("restores shortcuts without allowing the Recycle Bin or changing recent documents", () => {
    const saved = { ...link, movable: false, note: "", digest: undefined }
    const vault = [{ ...saved, restoreOnly: true }]
    expect(availableItems(vault, [saved.path], true)).toEqual(vault)
    expect(findingSelection(vault, vault, [saved.id]).canAct).toBe(true)
    expect(canRecycle([saved])).toBe(false)
    expect(canRecycle([...files, link])).toBe(false)
    const recent = ["Récents Windows", "Récents Office"].map((category) =>
      row(category, { category, path: link.path }),
    )
    expect(availableItems(recent, [], false)).toEqual(recent)
    expect(canRecycle(recent)).toBe(true)
    expect(directGroups(recent, [], "Aster Reader").regular).toEqual([])
  })

  it("distinguishes a known target from a verified shortcut in both languages", () => {
    const item = { ...link, note: match, movable: false }
    expect(lockedReason(item, { ignored: [] }, locales.fr)).toContain("La cible seule")
    expect(lockedReason(item, { ignored: [] }, locales.en)).toContain("target alone")
    expect(locales.en.term(link.note)).toBe("Verified shortcut")
  })
})

describe("read-only rows", () => {
  const options = { ignored: [] }
  it("explains the shared Blizzard agent and helper even in a failed preview", () => {
    for (const [note, en] of [
      ["Désinstalleur partagé avec un autre programme Blizzard", "Uninstaller shared with another Blizzard program"],
      ["Service de mise à jour de Battle.net", "Battle.net update service"],
    ]) {
      const item = row("Battle.net", { note, movable: false })
      expect(lockedReason(item, { ...options, preview: true }, locales.fr)).toBe(note)
      expect(lockedReason(item, { ...options, nameOnly: true }, locales.en)).toBe(en)
      expect(availableItems([item], [], false)).toEqual([])
    }
  })
  it("counts kept rows, not their size, keys or sub-values", () => {
    expect(keptLabel(1, locales.fr)).toBe("1 élément conservé")
    expect(keptLabel(7, locales.fr)).toBe("7 éléments conservés")
    expect(keptLabel(1, locales.en)).toBe("1 item kept")
    expect(keptLabel(7, locales.en)).toBe("7 items kept")
  })
  it("distinguishes preview, exclusion and a search without proof of removal", () => {
    const item = row("Aster Reader", { movable: false })
    expect(lockedReason(item, { ...options, preview: true }, locales.fr)).toBe(
      "Désinstallation non confirmée",
    )
    expect(lockedReason(item, { ignored: [item.path.toLowerCase()] }, locales.en)).toBe(
      "Excluded",
    )
    expect(lockedReason(item, { ...options, nameOnly: true }, locales.fr)).toContain("nom seul")
    expect(
      lockedReason({ ...item, note: "Nom seul · lecture seule" }, options, locales.en),
    ).toContain("name alone")
  })

  it("describes the actual restriction without suggesting elevation", () => {
    const reason = (item: Finding) => lockedReason(item, options, locales.en)
    expect(reason({ ...registry, path: "HKLM\\Software\\Aster Reader" })).toContain(
      "can’t back up",
    )
    expect(reason(row("peer", { note: "Autre application inscrite · lecture seule" }))).toBe(
      "May be used by another app",
    )
    expect(
      reason(row("log", { note: "Cache de l’installeur non vérifié · lecture seule" })),
    ).toBe("Unverified installer cache")
    expect(reason(row("other", { note: "Emplacement distinct · lecture seule" }))).toBe(
      "Outside the selected folder",
    )
    expect(
      reason(row("temp", { note: "Dossier temporaire · nom exact · lecture seule" })),
    ).toContain("does not identify")
    expect(reason(row("shared", { category: "Valeur de registre" }))).toContain(
      "shared with other apps",
    )
  })
})

describe("one confirmed uninstall", () => {
  it("only groups the verified local cache and protects settings and personal data", () => {
    const digest = "profile-v1:" + "f".repeat(64)
    const cache = row("Aster Reader", { digest, safety: bulk, note: "Cache de l’application" })
    const prefs = { ...cache, id: "prefs", note: "Préférences de l’application" }
    const mixed = { ...cache, id: "other", movable: false, note: "Données personnelles possibles" }
    expect(directGroups([cache, prefs, mixed], [], "Aster Reader", [cache.id])).toEqual({
      regular: [cache], individual: [prefs], locked: [mixed],
    })
    const available = availableItems([cache, prefs, mixed], [], false)
    expect(findingSelection(available, available, []).toggleVisible()).toEqual([cache.id])
  })

  const name = "Aster Reader"
  const local = row(name)
  const key = row("key", { category: "Registre", path: "HKCU\\Software\\Pollen Labs\\" + name })
  const copy = row("temp", { category: "Copie du désinstalleur", digest: "a".repeat(64) })
  const options = row("settings", {
    category: "Registre",
    reviewed: true,
    path: "HKCU\\Software\\Logitech\\LogiOptionsPlus",
  })

  it("requires explicit choices for exact names, keys, verified copies and Windows actions", () => {
    const locked = [
      { ...key, id: "shared", movable: false },
      { ...local, id: "partial", partial: true },
      { ...local, id: "reference", category: "Référence système" },
      { ...key, id: "value", category: "Valeur de registre" },
      { ...local, id: "manual", category: "Programme local" },
      { ...local, id: "review", reviewed: true },
      { ...machine, id: "stale", reviewed: false },
      { ...local, id: "restore", restoreOnly: true },
      { ...copy, id: "unsigned", digest: "" },
      row("Aster Reader Beta"),
      { ...key, id: "machineKey", path: "HKLM\\Software\\" + name },
      { ...key, id: "other", path: "HKCU\\Software\\Aster Reader Beta" },
      {
        ...key,
        id: "orphan",
        path: "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\" + name,
      },
    ]
    const items = [...locked, machine, key, local, copy]
    expect(directGroups(items, [], name, [local.id])).toEqual({
      regular: [],
      individual: [machine, key, local, copy],
      locked,
    })
  })

  it("keeps exact profile matches out of the group without a verified Local root", () => {
    const roaming = row("user", { path: "D:\\Roaming\\" + name })
    expect(directGroups([roaming, local], [], name, [local.id])).toEqual({
      regular: [],
      individual: [roaming, local],
      locked: [],
    })
    expect(directGroups([local], [], name).regular).toEqual([])
  })

  it("keeps a verified settings key separate and honors exclusions in both groups", () => {
    expect(directGroups([options], [], "Logi Options+").individual).toEqual([options])
    const exclusions = ["c:\\sample", "hkcu\\software\\logitech"]
    const items = [options, local, machine]
    expect(directGroups(items, exclusions, name)).toEqual({
      regular: [],
      individual: [],
      locked: items,
    })
  })
})

describe("scan and recovery boundaries", () => {
  it("uses the same cache evidence in both views, including shift ranges", () => {
    const cache = row("Atlas", { note: "Cache de l’application", safety: bulk, digest: "profile-v1:" + "3".repeat(64) })
    const generic = row("roaming", { name: "Atlas", path: "C:\\Roaming\\Atlas" })
    const unverified = { ...cache, id: "incomplete", safety: undefined }
    const rows = [cache, generic, unverified]
    const direct = directGroups(rows, [], "Atlas", rows.map(f => f.id))
    const selection = findingSelection(availableItems(rows, [], false), rows, [])
    expect(direct.regular).toEqual([cache])
    expect(selection.regular).toEqual(direct.regular)
    expect(selection.toggleRow(generic.id,cache.id)).toEqual([])
    expect(selection.toggleRow(generic.id)).toEqual([generic.id])
    expect(canRecycle([generic])).toBe(false)
  })
  it("requires the product schema even when the path looks generic", () => {
    for (const [vendor,name] of [["KDE e.V.", "KDiff3"], ["WinDirStat", "WinDirStat"], ["sqlitebrowser", "sqlitebrowser"]]) {
      const key = row(name, { category:"Registre", path:"HKCU\\Software\\"+vendor+"\\"+name })
      expect(availableItems([key],[],false)).toEqual([])
      const verified = {...key, digest:"hkcu-tree-v1:"+"e".repeat(64)}
      expect(availableItems([verified],[],false)).toEqual([verified])
      expect(availableItems([
        {...verified, path:"HKCU\\Software\\"+vendor},
        {...verified, path:verified.path+" Beta"},
        {...verified, path:verified.path+"\\General",name:"General"},
      ],[],false)).toEqual([])
      if (vendor === "sqlitebrowser") {
        expect(availableItems([{...verified, path:verified.path+" Beta", name:name+" Beta"}],[],false)).toEqual([])
      }
    }
  })
  it("keeps orphans visible but inert and separates unverified restores", () => {
    const orphan = row("orphan",{category:"Récupération",movable:false,partial:true})
    const old = row("legacy",{unverified:true})
    const rows = [orphan,old,registry]
    const available = availableItems(rows,[],true)
    expect(available).toEqual([old,registry])
    expect(findingSelection(available,rows,[],true).toggleVisible()).toEqual([registry.id])
    expect(findingSelection(available,rows,[registry.id,old.id],true).canAct).toBe(false)
  })
})
