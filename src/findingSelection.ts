import { allowedRows, type Finding } from "./model"

export const isSharedValue = (f: Finding) => f.category === "Valeur de registre"
export const isSystem = (f: Finding) => f.category === "Référence système"
export const isReference = (f: Finding) => isSystem(f) || isSharedValue(f)
export const needsReview = (f: Finding) => !!(f.reviewed || f.systemBin)
export const isMachineKey = (f: Finding) =>
  f.category === "Registre" && f.path.startsWith("HKLM\\")
const machineDataPrefix = "machine-data-v1:"
const machineDataNote = "Dossier de l’application · autorisation Windows"
const machineData = (f: Finding) => !!f.digest?.startsWith(machineDataPrefix)
export const isMachineItem = (f: Finding) => isMachineKey(f) || machineData(f)
const sha256 = /^[a-f0-9]{64}$/i
const userTreePrefix = "hkcu-tree-v1:"
const isUserTree = (f: Finding) =>
  f.category === "Registre" &&
  f.path.startsWith("HKCU\\Software\\") &&
  !!f.digest?.startsWith(userTreePrefix)

const profilePrefix = "profile-v1:"
const profileItem = (f: Finding) => !!f.digest?.startsWith(profilePrefix)
const profileLocations = new Map([
  ["Journal de l’application", ["Local", "Greenshot"]],
  ["Liste de lecture de l’application", ["Roaming", "MPC-HC"]],
  ["Dossier de profil vide", ["Roaming", "HeidiSQL"]],
])
const cacheNote = "Cache de miniatures"
const appCache = "Cache de l’application"
const lowCache = "Cache local vérifié"
const copy = "Copie des préférences"
const temporary = "Cache temporaire vérifié"
const installReference = "Ancien chemin d’installation"
const aliasPrefix = "hkcu-alias-v1:"
const valuePrefix = "hkcu-value-v1:"
export const historyValue = (f: Finding) => !!f.digest?.startsWith(valuePrefix)
const historyRoot = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\"
function supportedHistory(f: Finding) {
  if (f.category !== "Registre" || needsReview(f) || !sha256.test(f.digest!.slice(valuePrefix.length)) ||
      !f.path.startsWith(historyRoot)) return false
  const suffix = f.path.slice(historyRoot.length)
  const slot = /^UFH\\SHC \[(0|[1-9]\d{0,9})\]$/.exec(suffix)
  if (f.note === "Historique du raccourci") return !!slot && Number(slot[1]) <= 0xffffffff
  const badge = /^Explorer\\FeatureUsage\\AppBadgeUpdated \[\{6D809377-6AF0-444B-8957-A3773F02200E\}\\([^\[\]]+\.exe)\]$/i.exec(suffix)
  return f.note === "Historique des notifications" && !!badge && badge[1].length + 39 < 512 && badge[1].endsWith(".exe") &&
    badge[1].split("\\").every(part => !!part && part.trim() === part && !part.endsWith(".") &&
      !/[\/:*?"<>|\x00-\x1f]/.test(part))
}
const cacheKey = "Réglages du cache"
const verifiedCache = (f: Finding) =>
  f.category === "Dossier" && f.safety?.bulk === true && sha256.test(f.safety.hash) &&
  (f.note === cacheNote || f.note === appCache) && profileItem(f) && supportedProfile(f)

export const individualItem = (f: Finding) =>
  (["Dossier", "Raccourci", "Registre", "Copie du désinstalleur", "Programme local"].includes(f.category) && !verifiedCache(f)) ||
  requiresIndividualReview(f)
const requiresIndividualReview = (f: Finding) =>
  historyValue(f) ||
  isMachineItem(f) || isUserTree(f) || f.note === cacheKey || f.note === installReference ||
  (profileItem(f) && f.note !== cacheNote && f.note !== appCache)

// The native receipt is decisive. Stop offering an unchecked folder once
// another removal has taken away the evidence needed to verify it.
export function afterRemoval(rows: Finding[], completed: Set<string>) {
  const removed = rows.filter((f) => completed.has(f.id))
  return rows.filter((f) => !completed.has(f.id)).map((f) => {
    if (!f.movable) return f
    const same = removed.filter((item) => item.name === f.name)
    if (same.some((key) => (machineData(f) && isMachineKey(key)) ||
        (f.note === lowCache && key.note === cacheKey)))
      return { ...f, movable: false, note: "Réglage retiré" }
    if ((f.note === copy || f.note === temporary) && same.some((item) =>
        item.note === appCache || (f.note === copy &&
          (item.note === "Préférences de l’application" ||
           (item.category === "Registre" && item.path.startsWith("HKCU\\"))))))
      return { ...f, movable: false, note: "Référence retirée" }
    return f
  })
}

const plainName = (name: string) =>
  name.length >= 3 && name.trim() === name && !name.endsWith(".") && !/[\\/:*?"<>|\0]/.test(name)

function supportedMachineData(f: Finding) {
  if (!machineData(f)) return f.note !== machineDataNote
  const [hash, key, vendor, extra] = f.digest!.slice(machineDataPrefix.length).split(":")
  return (
    f.category === "Dossier" && f.note === machineDataNote && !needsReview(f) &&
    f.modified > 0 && plainName(f.name) && /^[a-z]:$/i.test(f.path.slice(0, 2)) &&
    f.path.slice(2) === "\\ProgramData\\" + f.name &&
    /^[a-f0-9]{64}$/.test(hash) && /^[a-f0-9]{64}$/.test(key) &&
    !!vendor && plainName(vendor) && extra === undefined
  )
}

function supportedProfile(f: Finding) {
  const expected = profileLocations.get(f.note)
  if (expected) {
    const [scope, folder] = expected
    return profileItem(f) && f.category === "Dossier" && !needsReview(f) &&
      sha256.test(f.digest!.slice(profilePrefix.length)) && f.name === folder &&
      /^[a-z]:\\/i.test(f.path) && f.path.endsWith("\\AppData\\" + scope + "\\" + folder) &&
      f.path.split("\\").slice(1).every((s) => s.trim() === s && s !== "" && s !== "." && s !== "..")
  }
  if (!profileItem(f)) return f.category !== "Réglages" &&
    !(f.category === "Dossier" && f.note === "Préférences de l’application") &&
    ![lowCache,copy,temporary].includes(f.note)
  if (needsReview(f) || !sha256.test(f.digest!.slice(profilePrefix.length))) return false
  if (f.path.split("\\").at(-1) !== f.name) return false
  if ([lowCache,copy,temporary].includes(f.note) || /\\AppData\\(?:LocalLow|Local\\Temp)\\/i.test(f.path))
    return f.category === "Dossier" && [lowCache,copy,temporary].includes(f.note) && plainName(f.name) &&
      /^[a-z]:\\/i.test(f.path) &&
      f.path.endsWith((f.note === temporary ? "\\AppData\\Local\\Temp\\" : "\\AppData\\LocalLow\\") + f.name) &&
      f.path.split("\\").slice(1).every((part) => part.trim() && part !== "." && part !== "..")
  if (f.category === "Réglages")
    return f.note === "Préférences de l’application" &&
      f.path.endsWith("\\SumatraPDF\\SumatraPDF-settings.txt")
  return (
    f.category === "Dossier" &&
    ((f.note === "Dossier d’installation vérifié" && f.path.endsWith("\\Programs\\" + f.name)) ||
      f.note === appCache || f.note === "Préférences de l’application" ||
      (f.note === cacheNote && f.path.endsWith("\\SumatraPDF\\sumatrapdfcache")))
  )
}

// Ownership and the ability to back up the key are established by the native scan.
// The WOW path names a registry view, never a publisher. Only a fixed
// installer-language schema is supported directly below that view.
function supportedRegistryPath(item: Finding) {
  if (historyValue(item)) return supportedHistory(item)
  if (item.note === "Historique du raccourci" || item.note === "Historique des notifications" ||
      item.path.toLowerCase().startsWith(historyRoot.toLowerCase())) return false
  if (/^HKCU\\Software\\(?:(?:WinDirStat|sqlitebrowser)(?:\\|$)|KDE e\.V\.\\KDiff3(?:\\|$))/i.test(item.path)) {
    return (item.path === "HKCU\\Software\\WinDirStat\\WinDirStat" ||
            item.path === "HKCU\\Software\\sqlitebrowser\\sqlitebrowser" ||
            item.path === "HKCU\\Software\\KDE e.V.\\KDiff3") &&
      !needsReview(item) && item.path.split("\\").at(-1) === item.name &&
      isUserTree(item) && sha256.test(item.digest!.slice(userTreePrefix.length))
  }
  if (item.note === installReference || item.digest?.startsWith(aliasPrefix)) {
    const parts = item.path.split("\\")
    return item.category === "Registre" && item.note === installReference && !needsReview(item) &&
      parts.length === 4 && parts[0] === "HKCU" && parts[1] === "Software" &&
      parts[2].toLowerCase() !== "7-zip" && plainName(parts[2]) && plainName(parts[3]) &&
      parts[3] === item.name && /^hkcu-alias-v1:[a-f0-9]{64}:[a-f0-9]{64}$/.test(item.digest || "")
  }
  if (item.category !== "Registre") return !/^HKLM\\/i.test(item.path)
  if (/^HKCU\\Software\\(?:7-Zip|HeidiSQL)(?:\\|$)/i.test(item.path)) {
    return (
      (item.name === "7-Zip" || item.name === "HeidiSQL") &&
      item.path === "HKCU\\Software\\" + item.name &&
      !needsReview(item) &&
      isUserTree(item) &&
      sha256.test(item.digest!.slice(userTreePrefix.length))
    )
  }
  if (isUserTree(item)) {
    const parts = item.path.split("\\")
    return (
      !needsReview(item) &&
      sha256.test(item.digest!.slice(userTreePrefix.length)) &&
      parts.length === 4 &&
      parts.at(-1) === item.name &&
      parts.every((part) => part.trim() && part !== "." && part !== "..")
    )
  }
  if (item.path.startsWith("HKCU\\Software\\")) return true
  if (!isMachineKey(item) || needsReview(item) || !sha256.test(item.digest || "")) return false
  const [, root, ...segments] = item.path.split("\\")
  const wow = segments[0] === "WOW6432Node"
  const parts = wow ? segments.slice(1) : segments
  const vendorProduct =
    parts.length === 2 && parts.every((name) => plainName(name) && name.toLowerCase() !== "wow6432node")
  const installerLanguage = wow && parts.length === 1 && parts[0] === "Notepad++"
  return (
    root === "Software" &&
    (vendorProduct || installerLanguage) &&
    (!wow || (item.name === parts.at(-1) && item.modified > 0 && item.bytes === 0)) &&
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
          ? !item.systemBin && item.category !== "Récupération" && !item.partial
          : !item.restoreOnly &&
            !item.partial &&
            (item.category !== "Raccourci" || verifiedShortcut(item)) &&
            supportedMachineData(item) &&
            supportedProfile(item) &&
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
        !f.restoreOnly && !f.unverified && f.category !== "Dossier" &&
        !profileItem(f) &&
        !machineData(f) &&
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
    if (needsReview(f)) reviewed.push(f)
    else if (saved ? f.unverified : individualItem(f)) individual.push(f)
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
    canAct: chosen.length > 0 && hidden === 0 && !(saved && chosen.length > 1 && chosen.some(f => f.unverified)),
    toggleVisible: () => update(regular, !all),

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
  _localFolders: string[] = [],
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
    } else if (requiresIndividualReview(item)) {
      individual.push(item)
    } else if (verifiedCache(item)) {
      regular.push(item)
    } else if (needsReview(item)) {
      if (reviewed && (systemBin ? category === "Dossier" : userKey)) individual.push(item)
      else locked.push(item)
    } else if (exact && category === "Dossier") {
      individual.push(item)
    } else if (
      (exact && userKey) ||
      category === "Raccourci" ||
      (category === "Copie du désinstalleur" && sha256.test(item.digest || ""))
    ) {
      individual.push(item)
    } else locked.push(item)
  }
  return { regular, individual, locked }
}
