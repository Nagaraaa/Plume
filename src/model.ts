export type AppInfo = {
  id: string
  name: string
  publisher: string
  website?: string
  comments?: string
  version: string
  location: string
  shared?: string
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

// An inventory ID can be reused by an upgrade or a different installation.
export function sameInstallation(before: AppInfo, after: AppInfo | undefined) {
  return (
    !!after &&
    before.id === after.id &&
    before.name === after.name &&
    before.publisher === after.publisher &&
    before.version === after.version &&
    before.kind === after.kind &&
    before.location === after.location &&
    before.uninstall === after.uninstall &&
    before.key === after.key &&
    before.family === after.family &&
    before.icon === after.icon &&
    before.when === after.when &&
    before.protected === after.protected &&
    !!before.missing === !!after.missing &&
    !!before.canHide === !!after.canHide &&
    before.shared === after.shared
  )
}

export function scanMatchesInventory(app: AppInfo, current: AppInfo[], removed: boolean) {
  if (removed)
    return !current.some(
      (a) =>
        a.id === app.id ||
        a.name.toLowerCase() === app.name.toLowerCase() ||
        (!!app.family && app.family === a.family),
    )
  return sameInstallation(
    app,
    current.find((a) => a.id === app.id),
  )
}

export function manualReview(a: AppInfo) {
  return (
    a.kind !== "Store" && (!a.protected || (a.kind === "EXE" && !!a.missing && !!a.canHide))
  )
}

type UninstallTarget = Pick<AppInfo, "id" | "kind" | "name" | "publisher">

function productText(value: string) {
  return value.trim().replace(/\s+/g, " ").toLowerCase()
}

function riotProduct(app: UninstallTarget) {
  if (app.kind === "Store") return
  const name = productText(app.name)
  const publisher = productText(app.publisher)
  // Only the full branded name is distinctive enough without a publisher.
  if (!publisher && name === "riot vanguard") return "Vanguard"
  if (!/^riot games(?:,? (?:inc|ltd)\.?)?$/i.test(publisher)) return
  if (name === "riot vanguard" || name === "vanguard") return "Vanguard"
  if (name === "valorant") return "VALORANT"
  if (name === "league of legends") return "League of Legends"
}

export function vanguardNote(queue: UninstallTarget[], catalog: UninstallTarget[]) {
  const products = queue.map(riotProduct)
  if (!products.some(Boolean)) return ""
  const selected = new Set(queue.map((a) => a.id))
  const remaining = new Set(catalog.filter((a) => !selected.has(a.id)).map(riotProduct))
  const games = (["VALORANT", "League of Legends"] as const).filter((game) =>
    remaining.has(game),
  )
  if (products.includes("Vanguard")) {
    const dependency = games.length
      ? games.join(" et ") + (games.length === 1 ? " a" : " ont") + " besoin de Vanguard. "
      : ""
    return (
      dependency +
      "Quittez les jeux et le client Riot. Après redémarrage, vérifiez que l’icône Vanguard a disparu."
    )
  }
  if (games.length)
    return "Quittez le client Riot. Gardez Vanguard pour " + games.join(" et ") + "."
  return "Quittez le client Riot. Si Vanguard reste installé, vérifiez si un autre jeu en a besoin avant de le retirer."
}

// Exact desktop product and publisher pairs. A vendor alone says nothing about
// the removal procedure for unrelated tools, browser extensions or plug-ins.
const removalGuides = [
  {
    id: "adobe-creative-cloud",
    label: "Guide Adobe",
    publisher: /^adobe(?:,? inc\.?| systems(?: incorporated)?)?$/,
    product: /^(?:adobe )?creative cloud(?: desktop(?: app)?)?$/,
    text: "Vérifiez la synchronisation des fichiers. Désinstallez les applications de la suite avant Creative Cloud.",
  },
  {
    id: "mcafee-uninstall",
    label: "Guide McAfee",
    publisher: /^mcafee(?:,? (?:llc|inc)\.?)?$/,
    product:
      /^mcafee[®™]?(?: (?:total protection|livesafe[®™]?(?: - internet security)?|internet security|antivirus plus))?$/,
    text: "Après redémarrage, laissez les dossiers McAfee restants en place.",
  },
  {
    id: "norton-uninstall",
    label: "Guide Norton",
    publisher: /^(?:(?:gen digital|nortonlifelock)(?:,? inc\.?)?|symantec corporation)$/,
    product:
      /^norton[®™]? (?:360(?: standard| deluxe| premium| advanced| for gamers)?|security(?: deluxe| premium)?|antivirus(?: plus)?)$/,
    text: "Fermez Norton. La désinstallation ne résilie pas votre abonnement.",
  },
  {
    id: "autodesk-uninstall",
    label: "Guide Autodesk",
    publisher: /^autodesk(?:,? inc\.?)?$/,
    product:
      /^(?:autodesk )?(?:autocad(?: lt)?|revit(?: lt)?|inventor(?: professional)?|3ds max|navisworks(?: manage| simulate)?|material library(?:(?: medium| low| base) resolution image library)?)(?: 20\d{2})?(?: - (?:english|français(?: \(french\))?))?$/,
    text: "Si vous gardez un logiciel Autodesk, conservez les bibliothèques de matériaux.",
  },
] as const

export function uninstallNotes(queue: UninstallTarget[], catalog: UninstallTarget[]) {
  const notes: { id: string; label: string; text: string }[] = []
  const riot = vanguardNote(queue, catalog)
  if (riot) notes.push({ id: "riot-vanguard", label: "Guide Riot", text: riot })
  const desktop = queue
    .filter((a) => a.kind !== "Store")
    .map((a) => ({ name: productText(a.name), publisher: productText(a.publisher) }))
  for (const { id, label, publisher, product, text } of removalGuides) {
    if (desktop.some((a) => publisher.test(a.publisher) && product.test(a.name)))
      notes.push({ id, label, text })
  }
  return notes
}

export type Finding = {
  restoreOnly?: boolean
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
export type Language = "fr" | "en"
export type Prefs = {
  language: Language
  checkUpdates: boolean
  theme: "dark" | "light" | "auto"
  dense: boolean
  layout: "grid" | "list"
  mode: Mode
  checkpoint: boolean
  after: "ask" | "auto"
  columns: Record<Column, boolean>
  ignored: string[]
}
export const defaults: Prefs = {
  language: "fr",
  checkUpdates: false,
  theme: "dark",
  dense: false,
  layout: "list",
  mode: "standard",
  checkpoint: false,
  after: "ask",
  columns: { name: true, publisher: true, version: true, when: true, bytes: true },
  ignored: [],
}
const sortOptions = { numeric: true, sensitivity: "base" } as const
const collators = {
  fr: new Intl.Collator("fr", sortOptions),
  en: new Intl.Collator("en", sortOptions),
}
export function normalize(value: string) {
  return value
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
}
export function formatSize(bytes: number, language: Language = "fr") {
  if (!bytes) return "—"
  const i = Math.min(4, Math.floor(Math.log(bytes) / Math.log(1024)))
  return (
    (bytes / 1024 ** i).toLocaleString(language === "fr" ? "fr-FR" : "en-US", {
      maximumFractionDigits: i >= 2 ? 1 : 0,
    }) +
    " " +
    (language === "fr" ? ["o", "Ko", "Mo", "Go", "To"] : ["B", "KB", "MB", "GB", "TB"])[i]
  )
}
export function displayDate(value: string, language: Language = "fr") {
  if (!value) return "—"
  const iso = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value)
  const stamp = /^(\d{2})\/(\d{2})\/(\d{4})( \d{2}:\d{2}(?::\d{2})?)?$/.exec(value)
  if (iso)
    return language === "fr"
      ? [iso[3], iso[2], iso[1]].join("/")
      : [iso[2], iso[3], iso[1]].join("/")
  if (stamp && language === "en")
    return [stamp[2], stamp[1], stamp[3]].join("/") + (stamp[4] ?? "")
  return value
}
export const labels: Record<Column, string> = {
  name: "Application",
  publisher: "Éditeur",
  version: "Version",
  when: "Installation",
  bytes: "Taille",
}
export const statusLabels = {
  all: "Tous les états",
  removable: "Désinstallables",
  missing: "Désinstalleur absent",
  protected: "Protégées",
  shared: "Dossier partagé",
}
export type AppStatus = keyof typeof statusLabels
export const searchFields = {
  all: "Tous les champs",
  name: "Nom",
  publisher: "Éditeur",
  version: "Version",
  location: "Emplacement",
  website: "Site web",
  comments: "Commentaire",
}
export type SearchField = keyof typeof searchFields

export function selectRange(rows: AppInfo[], checked: string[], anchor: string, end: string) {
  const start = rows.findIndex((a) => a.id === anchor)
  const stop = rows.findIndex((a) => a.id === end)
  if (stop < 0 || rows[stop].protected) return checked
  const selected = new Set(checked)
  const valid = start >= 0 && !rows[start].protected
  const add = valid ? selected.has(anchor) : !selected.has(end)
  const from = valid ? Math.min(start, stop) : stop
  const to = valid ? Math.max(start, stop) : stop
  for (const app of rows.slice(from, to + 1)) {
    if (app.protected) continue
    if (add) selected.add(app.id)
    else selected.delete(app.id)
  }
  return Array.from(selected)
}

export function refine(
  items: AppInfo[],
  term: string,
  group: number,
  sort: Column,
  reverse: boolean,
  status: AppStatus = "all",
  field: SearchField = "all",
  language: Language = "fr",
) {
  const collator = collators[language]
  const words = normalize(term).trim().split(/\s+/)
  return items
    .filter((a) => group === 0 || (group === 2) === (a.kind === "Store"))
    .filter((a) => {
      switch (status) {
        case "removable":
          return !a.protected
        case "missing":
          return a.missing
        case "protected":
          return a.protected && !a.missing
        case "shared":
          return !!a.shared
        default:
          return true
      }
    })
    .filter((a) => {
      if (!words[0]) return true
      const hay = normalize(
        field === "all"
          ? [a.name, a.publisher, a.version, a.kind, a.location, a.website, a.comments].join(
              " ",
            )
          : a[field] || "",
      )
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
export function preferenceData(raw: string | null, locale = "fr"): Prefs {
  if (raw === null) return { ...defaults, language: /^fr(?:-|$)/i.test(locale) ? "fr" : "en" }
  try {
    const p = JSON.parse(raw || "{}")
    const keys = Object.keys(labels) as Column[]
    return {
      language: p.language === "en" ? "en" : "fr",
      checkUpdates: p.checkUpdates === true,
      theme: p.theme === "light" || p.theme === "auto" ? p.theme : "dark",
      dense: p.dense === true,
      // Earlier releases saved true on every new profile without an explicit choice.
      after: p.after === "auto" ? "auto" : "ask",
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
