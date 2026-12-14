export type AppInfo = {
  id: string
  name: string
  publisher: string
  version: string
  location: string
  family: string
  protected: boolean
  missing?: boolean
  canHide?: boolean
  repairable?: boolean
  kind: "EXE" | "MSI" | "Store"
  scope: string
  when: string
  bytes: number
  key: string
  uninstall: string
  icon: string
}
export function manualReview(a: AppInfo) {
  return a.kind !== "Store" && (!a.protected || (a.kind === "EXE" && !!a.missing && !!a.canHide))
}
export type Finding = {
  digest?: string
  id: string
  name: string
  path: string
  category: string
  bytes: number
  partial: boolean
  movable: boolean
  modified: number
  note: string
  date: string
}
// Preserve the full note in exports, tooltips and search results.
export function findingCaption(f: Pick<Finding, "category" | "note" | "partial">) {
  let text = f.note.replace(/(?: · )?lecture seule$/i, "").trim()
  if (f.category === "Programme local" && text.startsWith("Retrait manuel ·"))
    text = "Programme local"
  if (f.category === "Cache web") text = text.replace(/ · fermez le navigateur$/i, "")
  if (f.category.startsWith("Récents ")) text = ""
  return [text, f.partial ? "Analyse partielle" : ""].filter(Boolean).join(" · ")
}

export type Launch = {
  id: string
  name: string
  command: string
  scope: string
  parked: boolean
  writable: boolean
  blocked: boolean
}
export type Log = { date: string; name: string; action: string }
export type Column = "name" | "publisher" | "version" | "when" | "bytes"
export type Prefs = {
  theme: "dark" | "light" | "auto"
  dense: boolean
  layout: "grid" | "list"
  mode: Mode
  checkpoint: boolean
  after: boolean
  columns: Record<Column, boolean>
  ignored: string[]
}
export const defaults: Prefs = {
  theme: "dark",
  dense: false,
  layout: "list",
  mode: "standard",
  checkpoint: false,
  after: true,
  columns: { name: true, publisher: true, version: true, when: true, bytes: true },
  ignored: [],
}
export const collator = new Intl.Collator("fr", { numeric: true, sensitivity: "base" })
export function normalize(value: string) {
  return value
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
}
export function formatSize(bytes: number) {
  if (!bytes) return "—"
  const i = Math.min(4, Math.floor(Math.log(bytes) / Math.log(1024)))
  return (
    (bytes / 1024 ** i).toLocaleString("fr-FR", { maximumFractionDigits: i >= 2 ? 1 : 0 }) +
    " " +
    ["o", "Ko", "Mo", "Go", "To"][i]
  )
}
export function displayDate(value: string) {
  return value ? value.split("-").reverse().join("/") : "—"
}
export const labels: Record<Column, string> = {
  name: "Application",
  publisher: "Éditeur",
  version: "Version",
  when: "Installation",
  bytes: "Taille",
}
export function refine(
  items: AppInfo[],
  term: string,
  group: number,
  sort: Column,
  reverse: boolean,
) {
  const words = normalize(term).trim().split(/\s+/)
  return items
    .filter((a) => group === 0 || (group === 2) === (a.kind === "Store"))
    .filter((a) => {
      const hay = normalize([a.name, a.publisher, a.version, a.kind].join(" "))
      return words.every((w) => hay.includes(w))
    })
    .sort((a, b) => {
      const l = a[sort],
        r = b[sort]
      if (!l !== !r) return l ? -1 : 1
      const cmp = typeof l === "number" ? l - Number(r) : collator.compare(String(l), String(r))
      return (reverse ? -cmp : cmp) || collator.compare(a.name, b.name)
    })
}

export type Source = "browsers" | "office" | "recent" | "manual" | "temp"
export type Mode = "standard" | "deep" | "force"
export const scanLabels: Record<Source, string> = {
  browsers: "Caches des navigateurs",
  office: "Documents récents Office",
  recent: "Documents récents Windows",
  manual: "Recherche manuelle",
  temp: "Fichiers temporaires",
}
export function exclusionPath(raw: string) {
  const value = raw
    .trim()
    .replace(/^"(.*)"$/, "$1")
    .replaceAll("/", "\\")
    .replace(/\\+$/, "")
    .replace(/^HKEY_CURRENT_USER\\/i, "HKCU\\")
    .replace(/^HKEY_LOCAL_MACHINE\\/i, "HKLM\\")
    .toLowerCase()
  if (!/^(?:[a-z]:|hkcu|hklm)\\[^\\]/.test(value)) return ""
  if (
    value
      .split("\\")
      .slice(1)
      .some((part) => !part || /[<>:"|?*\x00-\x1f]|[. ]$/.test(part))
  )
    return ""
  return value
}
export function overlapsExclusion(path: string, ignored: string[]) {
  const key = path.toLowerCase()
  return ignored.some((x) => {
    const other = x.toLowerCase()
    return key === other || key.startsWith(other + "\\") || other.startsWith(key + "\\")
  })
}
export function allowedRows(rows: Finding[], ignored: string[], saved: boolean) {
  if (saved) return rows
  return rows.filter((x) => x.movable && !overlapsExclusion(x.path, ignored))
}
export function preferenceData(raw: string | null): Prefs {
  try {
    const p = JSON.parse(raw || "{}")
    const keys = Object.keys(labels) as Column[]
    return {
      theme: p.theme === "light" || p.theme === "auto" ? p.theme : "dark",
      dense: p.dense === true,
      after: p.after !== false,
      layout: p.layout === "grid" ? "grid" : "list",
      checkpoint: p.checkpoint === true,
      mode: p.mode === "deep" ? "deep" : "standard",
      columns: Object.fromEntries(
        keys.map((k) => [k, k === "name" || p.columns?.[k] !== false]),
      ) as Record<Column, boolean>,
      ignored: Array.isArray(p.ignored)
        ? p.ignored
            .filter((s: unknown) => typeof s === "string")
            .map((s: string) => s.toLowerCase())
        : [],
    }
  } catch {
    return defaults
  }
}
