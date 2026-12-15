import { describe, expect, it } from "vitest"
import { availableItems, canRecycle, directGroups, findingSelection } from "./findingSelection"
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

const files = [row("A"), row("B"), row("C")]
const registry = row("R", { category: "Registre", path: "HKCU\\Software\\Demo" })
const items = [...files, registry]
const profile = row("profile", { reviewed: true })
const machine = row("machine", { reviewed: true, systemBin: true })
const mixedScan = [files[0], profile, files[1], machine, files[2]]

describe("scan result selection", () => {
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
    expect(stale.toggleVisible()).toEqual(["B", "C", "R"])
    expect(availableItems(rows, [], false, true)).toEqual([])
  })

  it("keeps the selection across filters and requires all chosen items to be visible before acting", () => {
    const filtered = findingSelection(items, [registry], ["A"])
    expect(filtered.hidden).toBe(1)
    expect(filtered.canAct).toBe(false)
    expect(filtered.mixed).toBe(false)
    const both = filtered.toggleVisible()
    expect(both).toEqual(["A", "R"])
    const after = findingSelection(items, [registry], both)
    expect(after.all).toBe(true)
    expect(after.canAct).toBe(false)
    expect(after.toggleVisible()).toEqual(["A"])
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
    expect(range.toggleRow("A", "R")).toEqual(["R", "A", "C"])
    const clear = findingSelection(items, visible, ["B", "C", "R"])
    expect(clear.toggleRow("R", "A")).toEqual(["B"])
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

  it("requires an explicit choice for each review row or its visible group", () => {
    const empty = findingSelection(mixedScan, mixedScan, [])
    const one = findingSelection(mixedScan, mixedScan, empty.toggleRow("machine"))
    expect(one.chosen).toEqual([machine])
    expect(one.mixed).toBe(false)
    expect(one.canAct).toBe(true)
    expect(one.toggleRow("machine")).toEqual([])
    const both = findingSelection(mixedScan, mixedScan, one.toggleReviewed())
    expect(both.chosen).toEqual([profile, machine])
    expect(both.allReviewed).toBe(true)
    expect(both.toggleReviewed()).toEqual([])
    const filtered = findingSelection(mixedScan, [profile], ["A", "machine"])
    expect(filtered.toggleVisible()).toEqual(["A", "machine"])
    expect(filtered.toggleReviewed()).toEqual(["A", "machine", "profile"])
    expect(filtered.hidden).toBe(2)
    expect(filtered.canAct).toBe(false)
    const profileOnly = findingSelection(mixedScan, [profile], filtered.toggleReviewed())
    expect(profileOnly.allReviewed).toBe(true)
    expect(profileOnly.toggleReviewed()).toEqual(["A", "machine"])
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
    expect(selection.toggleReviewed()).toEqual(["profile"])
    expect(availableItems(rows, [], false, true)).toEqual([])
  })

  it("never includes a Windows Recycle Bin entry in ordinary bulk selection", () => {
    const binOnly = row("bin", { systemBin: true })
    const scan = findingSelection([binOnly], [binOnly], [])
    expect(scan.regular).toEqual([])
    expect(scan.toggleVisible()).toEqual([])
    expect(scan.toggleRow("bin", null)).toEqual([])
    expect(scan.toggleReviewed()).toEqual(["bin"])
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
    expect(selection.toggleReviewed()).toEqual(["A", "profile"])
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
      regular: [link],
      individual: [],
      locked,
    })
    expect(findingSelection(eligible, scan, ["target"]).toggleVisible()).toEqual([link.id])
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
  const name = "Aster Reader"
  const local = row(name)
  const key = row("key", { category: "Registre", path: "HKCU\\Software\\Pollen Labs\\" + name })
  const copy = row("temp", { category: "Copie du désinstalleur", digest: "a".repeat(64) })
  const options = row("settings", {
    category: "Registre",
    reviewed: true,
    path: "HKCU\\Software\\Logitech\\LogiOptionsPlus",
  })

  it("only groups eligible exact results and verified copies, never the Windows action", () => {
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
      regular: [key, local, copy],
      individual: [machine],
      locked,
    })
  })

  it("keeps exact profile matches out of the group without a verified Local root", () => {
    const roaming = row("user", { path: "D:\\Roaming\\" + name })
    expect(directGroups([roaming, local], [], name, [local.id])).toEqual({
      regular: [local],
      individual: [roaming],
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
