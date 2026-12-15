import { allowedRows, type Finding } from "./model"

export const isSharedValue = (f: Finding) => f.category === "Valeur de registre"
export const isSystem = (f: Finding) => f.category === "Référence système"
export const isReference = (f: Finding) => isSystem(f) || isSharedValue(f)
export const needsReview = (f: Finding) => !!(f.reviewed || f.systemBin)
export const isMachineKey = (f: Finding) =>
  f.category === "Registre" && f.path.startsWith("HKLM\\")
const sha256 = /^[a-f0-9]{64}$/i

// Ownership and the ability to back up the key are established by the native scan.
// The machine-key backup and restore workflow only supports the native 64-bit view.
function supportedRegistryPath(item: Finding) {
  if (item.category !== "Registre") return !/^HKLM\\/i.test(item.path)
  if (item.path.startsWith("HKCU\\Software\\")) return true
  if (!isMachineKey(item) || needsReview(item) || !sha256.test(item.digest || "")) return false
  const [, root, ...parts] = item.path.split("\\")
  return (
    root === "Software" &&
    parts.length === 2 &&
    parts[0].toLowerCase() !== "wow6432node" &&
    parts.every((part) => part.trim() && part !== "." && part !== "..") &&
    (item.note === "Clé de l’application vérifiée" ||
      item.note === "Clé de l’application vérifiée · autorisation Windows")
  )
}

// Only narrow the native scan. A target match alone is not a verified shortcut.
function verifiedShortcut(item: Finding) {
  return (
    !needsReview(item) &&
    /\.lnk$/i.test(item.path) &&
    sha256.test(item.digest || "") &&
    item.note === "Raccourci vérifié"
  )
}

export function availableItems(
  items: Finding[],
  ignored: string[],
  saved: boolean,
  preview = false,
) {
  if (preview) return []
  return allowedRows(
    items.filter(
      (item) =>
        !isReference(item) &&
        (saved
          ? !item.systemBin
          : !item.restoreOnly &&
            !item.partial &&
            (item.category !== "Raccourci" || verifiedShortcut(item)) &&
            supportedRegistryPath(item) &&
            (!item.systemBin || (item.reviewed && item.category === "Dossier"))),
    ),
    ignored,
    saved,
  )
}

export function canRecycle(chosen: Finding[]) {
  return (
    chosen.length > 0 &&
    chosen.every(
      (f) =>
        !f.restoreOnly &&
        f.category !== "Registre" &&
        f.category !== "Raccourci" &&
        (f.category !== "Programme local" || !!f.digest),
    )
  )
}

// A filter only changes the rows in view. Eligibility always comes from the
// complete, current scan, so stale identifiers never reach a file operation.
export function findingSelection(
  available: Finding[],
  visible: Finding[],
  marks: string[],
  saved = false,
) {
  const selected = new Set(marks)
  const chosen = available.filter((f) => selected.has(f.id))
  const inView = new Set(visible.map((f) => f.id))
  const hidden = chosen.filter((f) => !inView.has(f.id)).length
  const regular: Finding[] = []
  const individual: Finding[] = []
  const reviewed: Finding[] = []
  for (const f of available) {
    if (!inView.has(f.id)) continue
    if (!saved && isMachineKey(f)) individual.push(f)
    else if (needsReview(f)) reviewed.push(f)
    else regular.push(f)
  }
  const regularCount = regular.filter((f) => selected.has(f.id)).length
  const all = regular.length > 0 && regularCount === regular.length
  const allReviewed = reviewed.length > 0 && reviewed.every((f) => selected.has(f.id))

  function update(range: Finding[], checked: boolean) {
    const next = new Set(chosen.map((f) => f.id))
    for (const f of range) {
      if (checked) next.add(f.id)
      else next.delete(f.id)
    }
    return [...next]
  }

  return {
    chosen,
    regular,
    individual,
    reviewed,
    hidden,
    all,
    allReviewed,
    mixed: !all && regularCount > 0,
    canAct: chosen.length > 0 && hidden === 0,
    toggleVisible: () => update(regular, !all),
    toggleReviewed: () => update(reviewed, !allReviewed),
    // undefined = direct click, null = Shift without an existing anchor.
    // An explicitly selected item never joins a range, even as its endpoint.
    toggleRow(id: string, anchor?: string | null) {
      const row = regular.findIndex((f) => f.id === id)
      if (row === -1) {
        const single =
          anchor === undefined &&
          (individual.find((f) => f.id === id) || reviewed.find((f) => f.id === id))
        return single ? update([single], !selected.has(id)) : chosen.map((f) => f.id)
      }
      const from = anchor ? regular.findIndex((f) => f.id === anchor) : -1
      if (from === -1 || from === row) return update([regular[row]], !selected.has(id))
      return update(
        regular.slice(Math.min(from, row), Math.max(from, row) + 1),
        selected.has(regular[from].id),
      )
    },
  }
}

// Only for single, receipt-backed removals. The native scan determines ownership
// and revalidates every item on commit. This view may narrow that set further.
export function directGroups(
  items: Finding[],
  ignored: string[],
  name: string,
  localFolders: string[] = [],
) {
  const available = new Set(availableItems(items, ignored, false))
  const regular: Finding[] = []
  const individual: Finding[] = []
  const locked: Finding[] = []
  for (const item of items) {
    const { category, path, reviewed, systemBin } = item
    const exact = !!name && path.split("\\").at(-1)?.toLowerCase() === name.toLowerCase()
    const userKey =
      category === "Registre" && /^HKCU\\Software\\(?:[^\\]+\\)?[^\\]+$/i.test(path)
    if (!available.has(item)) {
      locked.push(item)
    } else if (isMachineKey(item)) {
      individual.push(item)
    } else if (needsReview(item)) {
      if (reviewed && (systemBin ? category === "Dossier" : userKey)) individual.push(item)
      else locked.push(item)
    } else if (exact && category === "Dossier") {
      if (localFolders.includes(item.id)) regular.push(item)
      else individual.push(item)
    } else if (
      (exact && userKey) ||
      category === "Raccourci" ||
      (category === "Copie du désinstalleur" && sha256.test(item.digest || ""))
    ) {
      regular.push(item)
    } else locked.push(item)
  }
  return { regular, individual, locked }
}
