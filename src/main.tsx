import React, { useEffect, useRef, useState, useMemo, ReactNode } from "react"
import { createRoot } from "react-dom/client"
import { afterRemoval } from "./findingSelection"
import { I18n, locales, useI18n, type Translator } from "./i18n"
import { invoke } from "@tauri-apps/api/core"
import { getCurrentWindow, UserAttentionType } from "@tauri-apps/api/window"
import {
  LayoutGrid,
  Power,
  BrushCleaning,
  History,
  Settings2,
  ArchiveRestore,
  Wrench,
  Minus,
  Square,
  X,
  Sun,
  Moon,
  RefreshCw,
  Search,
  Download,
  ArrowDown,
  ArrowUp,
  Crosshair,
  FileSearch,
  FolderOpen,
  Copy,
  ArrowUpRight,
  Package,
  Trash2,
  Check,
  Columns3,
  ChevronDown,
  ListFilter,
  Monitor,
  Clock3,
  LoaderCircle,
  HardDrive,
  ShieldCheck,
  Cpu,
  Activity,
  AppWindow,
  Boxes,
  ClipboardList,
  CirclePlay,
  ChevronRight,
  TriangleAlert,
  FolderSearch,
  ExternalLink,
  ArrowLeft,
  type LucideIcon,
} from "lucide-react"
import {
  AppInfo,
  AppStatus,
  SearchField,
  searchFields,
  Finding,
  Launch,
  Log,
  Column,
  Prefs,
  defaults,
  Language,
  labels,
  battleNetGames,
  isWow,
  manualReview,
  refine,
  sameInstallation,
  scanMatchesInventory,
  uninstallNotes,
  uninstallOrder,
  vendorGuide,
  selectRange,
  statusLabels,
  normalize,
} from "./model"
import { Btn, Empty, CheckBox, Switch, toggle, Logo, Dialog, SearchBox } from "./components"
import { AppIcons, IconContext } from "./appIcons"
import mark from "./mark.svg"
import "./style.css"
import "./polish.css"
import { Inspector } from "./Inspector"
import { BattleNetGuide, BattleNetNote } from "./BattleNet"
import { VendorNotice } from "./VendorNotice"
import { Updates, useUpdates, version } from "./Updates"
import { Tutorial } from "./Tutorial"
import { Cleaner } from "./Cleaner"
import { ScanChoice } from "./ScanChoice"
import type { SearchTarget } from "./removals"
import { DirectResults } from "./DirectResults"
import { Findings } from "./Findings"
import { directGroups } from "./findingSelection"
import {
  InstallWatch,
  type WatchState,
  type WatchReport,
  type WatchSummary,
} from "./InstallWatch"
import { Mode, Source, scanLabels, preferenceData, exclusionPath } from "./model"
import {
  List,
  FileSymlink,
  ChartNoAxesCombined,
  FileClock,
  HeartPulse,
  HardDriveDownload,
  Grid2X2,
  MousePointer2,
  FolderCog,
  Pin,
  PinOff,
  ScanLine,
} from "lucide-react"

function navigation(t: Translator) {
  return [
    [t("Applications", "Apps"), LayoutGrid],
    [t("Démarrage", "Startup"), Power],
    [t("Résidus", "Leftovers"), FolderSearch],
    [t("Récupération", "Recovery"), ArchiveRestore],
    [t("Historique", "History"), History],
    [t("Outils", "Tools"), Wrench],
    [t("Réglages", "Settings"), Settings2],
    [t("Suivi d’installation", "Installation tracking"), ScanLine],
  ] as const
}
const watchPage = 7
const postPage = 8
function progressLabels(t: Translator) {
  return {
    start: t("Relevé initial", "Taking initial snapshot"),
    finish: t("Comparaison en cours", "Comparing snapshots"),
    verify: t("Vérification des ajouts", "Checking additions"),
    cancel: t("Arrêt du suivi", "Stopping tracking"),
  }
}
const win = getCurrentWindow()
async function returnFromUninstaller() {
  try {
    if (await win.isMinimized()) await win.unminimize()
  } catch {
    // Attention can still be requested if the window state is unavailable.
  }
  await win.requestUserAttention(UserAttentionType.Informational).catch(() => {})
}
type UninstallResult = {
  gone: boolean
  restart: boolean
  receipt?: string | null
  pending?: string | null
}
type ScanTarget = SearchTarget & { failure?: string }
const blizzardGameRedirect = "Le désinstalleur a renvoyé le code 8."
function failedPreview(
  app: AppInfo,
  current: AppInfo[] | undefined,
  error: string,
  t: Translator,
): ScanTarget | null {
  const code = /^Le désinstalleur a renvoyé le code (-?\d+)\.$/.exec(error)?.[1]
  const missing = error === "Désinstalleur introuvable. Essayez la recherche de résidus."
  if ((!code && !missing) || !current || app.protected || app.missing) return null
  const matches = current.filter((item) => item.id === app.id)
  // Some vendor uninstallers drop their registration before returning an
  // error. The updated catalog can suggest a name, never a successful removal.
  if (!matches.length && code && Number(code) !== 0) {
    const guide = vendorGuide(app)
    if (
      guide &&
      scanMatchesInventory(app, current, true) &&
      !current.some((item) => vendorGuide(item) === guide)
    ) {
      return {
        name: app.name,
        external: "app",
        failure: t(error, `The uninstaller returned code ${code}.`),
      }
    }
  }
  if (matches.length !== 1) return null
  const fresh = matches[0]
  // A vanished EXE changes these derived flags, never the registered command or UID.
  const expected = missing && fresh.missing && fresh.protected
    ? { ...app, missing: true, protected: true, canHide: fresh.canHide }
    : app
  if (fresh.scope !== app.scope || !sameInstallation(expected, fresh)) return null
  return {
    name: fresh.name,
    preview: fresh,
    failure: missing
      ? t("Désinstalleur introuvable.", "Uninstaller not found.")
      : t(`Échec de la désinstallation (code ${code}).`, `Uninstall failed (code ${code}).`),
  }
}
type ScanRequest = {
  direct?: boolean
  title: string
  mode: Mode
  removed?: boolean
  allowManual?: boolean
  from?: number
  review?: ScanTarget
  app?: AppInfo
  fields: {
    id?: string
    preview?: boolean
    receipt?: string
    query?: string | null
    target?: string
    source?: Source | null
    days?: number
    types?: string[] | null
  }
}
type ScanReport = { hits: Finding[]; incomplete: string[]; localFolders?: string[] }
type ScanResult = {
  localFolders?: string[]
  denied?: string[]
  quarantined?: number
  recycled?: number
  request: ScanRequest
  hits: Finding[]
  incomplete?: string[]
  revision: number
  error?: string
}
type QueueItem = AppInfo & { receipt?: string }

function readPrefs(): Prefs {
  try {
    return preferenceData(localStorage.getItem("prefs"), navigator.language)
  } catch {
    return defaults
  }
}
function windowsTools(t: Translator): [string, string, LucideIcon][] {
  return [
    ["settings", t("Applications installées", "Installed apps"), AppWindow],
    ["programs", t("Programmes et fonctionnalités", "Programs and Features"), Boxes],
    ["components", t("Fonctionnalités Windows", "Windows Features"), Package],
    ["startup", t("Applications au démarrage", "Startup apps"), Power],
    ["manager", t("Gestionnaire des tâches", "Task Manager"), Activity],
    ["services", "Services", Settings2],
    ["restore", t("Protection du système", "System Protection"), ShieldCheck],
    ["checkpoint", t("Créer un point de restauration", "Create a restore point"), ShieldCheck],
    ["storage", t("Stockage", "Storage"), HardDrive],
    ["disk", t("Nettoyage de disque", "Disk Cleanup"), BrushCleaning],
    ["drivers", t("Gestionnaire de périphériques", "Device Manager"), Cpu],
    ["event", t("Observateur d’événements", "Event Viewer"), ClipboardList],
    ["monitor", t("Moniteur de ressources", "Resource Monitor"), Monitor],
    ["info", t("Informations système", "System Information"), Monitor],
    ["partitions", t("Gestion des disques", "Disk Management"), HardDrive],
    ["optimize", t("Optimiser les lecteurs", "Optimize Drives"), HardDriveDownload],
    ["scheduler", t("Planificateur de tâches", "Task Scheduler"), Clock3],
    ["resources", t("Analyseur de performances", "Performance Monitor"), ChartNoAxesCombined],
    ["stability", t("Moniteur de fiabilité", "Reliability Monitor"), HeartPulse],
    ["recovery", t("Restauration du système", "System Restore"), ArchiveRestore],
    ["updates", t("Historique des mises à jour", "Update history"), FileClock],
    ["defaultapps", t("Applications par défaut", "Default apps"), Grid2X2],
    ["fileoptions", t("Options de l’Explorateur", "File Explorer Options"), FolderCog],
  ]
}
function firstVisit() {
  try {
    return (
      localStorage.getItem("prefs") === null && localStorage.getItem("plume.version") === null
    )
  } catch {
    return false
  }
}

function App({ initial, diagnostic }: { initial: Prefs; diagnostic: boolean }) {
  const [pref, setPref] = useState(initial)
  const [icons] = useState(() => new AppIcons((ids) => invoke("app_icons", { ids })))
  return (
    <I18n.Provider value={locales[pref.language]}>
      <IconContext.Provider value={icons}>
        <Workspace
          pref={pref}
          diagnostic={diagnostic}
          settings={(change) => setPref((previous) => ({ ...previous, ...change }))}
        />
      </IconContext.Provider>
    </I18n.Provider>
  )
}

function Workspace({
  pref,
  diagnostic,
  settings,
}: {
  pref: Prefs
  diagnostic: boolean
  settings: (change: Partial<Prefs>) => void
}) {
  const [view, setPage] = useState(0),
    [systemDark, setSystemDark] = useState(matchMedia("(prefers-color-scheme: dark)").matches)
  const locale = useI18n()
  const { t, term: localize, date: displayDate, size: formatSize } = locale
  const nav = useMemo(() => navigation(t), [t])
  const watchLabels = useMemo(() => progressLabels(t), [t])
  const systemTools = useMemo(() => windowsTools(t), [t])
  const dark = pref.theme === "dark" || (pref.theme === "auto" && systemDark)
  React.useLayoutEffect(() => {
    document.documentElement.style.colorScheme = dark ? "dark" : "light"
    void invoke("set_dialog_theme", { dark }).catch(() => {})
  }, [dark])
  const [catalog, setCatalog] = useState<AppInfo[]>([]),
    [loading, setLoading] = useState(true),
    [storeLoading, setStoreLoading] = useState(true),
    [storeError, setStoreError] = useState(false)
  const [watch, setWatch] = useState<WatchState | null>(null)
  const icons = React.useContext(IconContext)
  const [term, search] = useState(""),
    [group, setGroup] = useState(0)
  const [exclusionInput, setExclusionInput] = useState("")
  const nextPath = exclusionPath(exclusionInput)
  const [statusFilter, filterStatus] = useState<AppStatus>("all")
  const [field, setField] = useState<SearchField>("all")
  const anchor = useRef("")
  const contextOrigin = useRef<HTMLButtonElement | null>(null)
  const contextMenu = useRef<HTMLDivElement>(null)
  const [context, setContext] = useState<{ app: AppInfo; x: number; y: number } | null>(null)
  const [sort, setSort] = useState<Column>("name"),
    [reverse, setRev] = useState(false),
    [selected, select] = useState(""),
    [batch, setBatch] = useState<string[]>([])
  const [popup, pop] = useState(""),
    [modal, show] = useState(() => (!diagnostic && firstVisit() ? "tutorial" : "")),
    [busy, setBusy] = useState(""),
    [toast, setToast] = useState(""),
    [countdown, setCount] = useState(0)
  const notify = (message: string) => setToast(localize(message))
  const updates = useUpdates(pref.checkUpdates, diagnostic, () =>
    show((current) => current || "updates"),
  )
  const tutorialLabel = t("Tutoriel", "Tutorial")
  const updateLabel = t("Mises à jour", "Updates")
  const [switching, setSwitching] = useState(false)
  async function switchLanguage(language: Language) {
    if (pref.language === language || switching) return
    setSwitching(true)
    try {
      await invoke("set_language", { language })
      document.documentElement.lang = language
      setToast("")
      settings({ language })
    } catch {
      notify(t("Impossible de changer de langue.", "Couldn’t change language."))
    } finally {
      setSwitching(false)
    }
  }
  const scanLabel = (mode: Mode) =>
    mode === "deep" ? t("Scan avancé en cours", "Advanced scan in progress") : t("Scan en cours", "Scanning")
  const interrupt =
    [t("Analyse en cours", "Scanning"), scanLabel("standard"), scanLabel("deep")].includes(busy)
      ? "cancel_scan"
      : [watchLabels.start, watchLabels.finish, watchLabels.verify].includes(busy)
        ? "watch_cancel"
        : null
  const cancelMeasurement = () => {
    if (interrupt) void invoke(interrupt).catch((e) => notify(String(e)))
  }
  const stopAfterCurrent = useRef(false)
  const [canStop, setCanStop] = useState(false)
  const [scanChoice, setScanChoice] = useState<ScanTarget | null>(null)
  const [guided, setGuided] = useState<{ game: AppInfo; failed: boolean } | null>(null)
  const [pending, setPending] = useState<SearchTarget | null>(null)
  const checking = useRef(false)
  const [probing, setProbing] = useState(false)
  const [stillListed, setStillListed] = useState(false)
  const [filesTab, setFilesTab] = useState(false)
  const [details, setDetails] = useState(false)
  const [batchMode, setBatchMode] = useState<"standard" | "deep">("standard")
  const [queue, setQueue] = useState<QueueItem[]>([]),
    [resultError, setResultError] = useState(""),
    [fileErrors, setFileErrors] = useState<string[]>([]),
    [status, setStatus] = useState<string[]>([]),
    [match, setMatch] = useState<{ path: string; ids: string[] } | null>(null)
  const [starts, setStarts] = useState<Launch[]>([]),
    [filter, setFilter] = useState(""),
    [logs, setLogs] = useState<Log[]>([])
  const [scan, setScan] = useState<ScanResult | null>(null),
    [vault, setVault] = useState<Finding[]>([]),
    [marks, markFiles] = useState<string[]>([]),
    [pin, setPin] = useState(false),
    [withPoint, setPoint] = useState(false),
    [shortcuts, setShortcuts] = useState<{ name: string; path: string; scope: string }[]>([])
  const page = view === postPage && !scan ? 0 : view
  const currentScan = page === 2 || page === postPage ? scan?.request : undefined
  const simpleResults = currentScan?.direct && !details && currentScan.mode !== "force"
  const directItems = useMemo(
    () => currentScan?.direct && scan
      ? directGroups(scan.hits, pref.ignored, currentScan.title, scan.localFolders)
      : undefined,
    [currentScan, scan, pref.ignored],
  )
  // A list of kept items offers the same next step as an empty scan.
  const suggestAdvanced = currentScan?.mode === "standard" && directItems &&
    !directItems.regular.length && !directItems.individual.length &&
    !scan?.error && !scan?.quarantined && !scan?.recycled
  const notes = modal === "uninstall" ? uninstallNotes(queue, catalog) : []
  const games = modal === "uninstall" ? battleNetGames(queue, catalog) : []
  const externalApp =
    modal === "postScan" && scanChoice?.preview && vendorGuide(scanChoice.preview)
      ? scanChoice.preview
      : undefined
  const launcherOnly = games.length > 0 && queue.length === 1 && queue[0].blizzard === "launcher"
  const singleGame = queue.length === 1 && isWow(queue[0])
  const eaOnly = queue.length === 1 && vendorGuide(queue[0]) === "ea-app"
  const inTools = page === 1 || page === watchPage || (page === 2 && filesTab)
  const toolPages: [number, string, LucideIcon][] = [
    [watchPage, t("Suivre une installation", "Track an installation"), ScanLine],
    [1, nav[1][0], Power],
    [2, t("Fichiers et caches", "Files and caches"), BrushCleaning],
  ]
  const inventories = useRef(new Map<boolean, AppInfo[]>()),
    refreshing = useRef(new Map<boolean, Promise<void>>()),
    list = useRef<HTMLDivElement>(null),
    cancelTarget = useRef(false)
  const shown = useMemo(
    () =>
      refine(
        match ? catalog.filter((x) => match.ids.includes(x.id)) : catalog,
        term,
        group,
        sort,
        reverse,
        statusFilter,
        field,
        pref.language,
      ),
    [catalog, match, term, group, sort, reverse, statusFilter, field, pref.language],
  )
  function checkApp(id: string, shift: boolean) {
    const start = shift ? anchor.current : ""
    if (!start) anchor.current = id
    setBatch((prev) => selectRange(shown, prev, start, id))
  }
  function openContext(app: AppInfo, origin: HTMLButtonElement, x: number, y: number) {
    if (busy) return
    contextOrigin.current = origin
    pop("")
    setContext({
      app,
      x: Math.min(Math.max(8, x), innerWidth - 278),
      y: Math.min(Math.max(8, y), innerHeight - 320),
    })
  }
  useEffect(() => {
    if (context) contextMenu.current?.querySelector("button")?.focus({ preventScroll: true })
  }, [context])
  const active = shown.find((x) => x.id === selected)
  const columns = (Object.keys(labels) as Column[]).filter(
    (k) => pref.columns[k] && (!active || ["name", "bytes"].includes(k)),
  )
  const rowsStyle = {
    gridTemplateColumns:
      "28px " +
      columns
        .map(
          (k) =>
            ({
              name: "minmax(152px,2fr)",
              publisher: "minmax(90px,1.18fr)",
              version: "minmax(76px,.85fr)",
              when: "105px",
              bytes: "87px",
            })[k],
        )
        .join(" ") +
      " 26px",
  }
  const copy = (v: string) =>
    navigator.clipboard
      .writeText(v)
      .then(() => notify(t("Copié", "Copied")))
      .catch(() => notify(t("Copie indisponible", "Couldn’t copy to clipboard")))
  const tool = (id: string) => invoke("tool", { id }).catch((e) => notify(String(e)))
  async function work(
    label: string,
    fn: () => Promise<void>,
    onError: (message: string) => void = notify,
  ) {
    if (busy) return
    setBusy(label)
    pop("")
    try {
      await fn()
      return true
    } catch (err) {
      onError(String(err))
      return false
    } finally {
      setBusy("")
    }
  }
  function refreshKind(store: boolean) {
    // Each native request also replaces a per-source cache. Do not let two
    // refreshes for the same source complete in the opposite order.
    const pending = refreshing.current.get(store)
    if (pending) return pending
    const setReading = store ? setStoreLoading : setLoading
    setReading(true)
    if (store) setStoreError(false)
    const previous = inventories.current.get(store) ?? []
    const update = invoke<AppInfo[]>("inventory_list", { store })
      .then((data) => {
        inventories.current.set(store, data)
      })
      .catch((e) => {
        inventories.current.delete(store)
        if (store) setStoreError(true)
        else notify(String(e))
      })
      .finally(() => {
        const current = inventories.current.get(store)
        const data = current ?? []
        const fresh = new Map(data.map((app) => [app.id, app]))
        const stale = new Set(
          previous.filter((a) => !sameInstallation(a, fresh.get(a.id))).map((a) => a.id),
        )
        if (stale.size) {
          const keep = (id: string) => !stale.has(id)
          setBatch((ids) => ids.filter(keep))
          select((id) => (keep(id) ? id : ""))
          setMatch((m) => m && { ...m, ids: m.ids.filter(keep) })
        }
        setScan((old) => {
          const app = old?.request.app
          if (!app || (app.kind === "Store") !== store) return old
          return current && scanMatchesInventory(app, current, !!old?.request.removed)
            ? old
            : null
        })
        const catalog = Array.from(inventories.current.values()).flat()
        icons?.replaceCatalog(catalog)
        setCatalog(catalog)
        refreshing.current.delete(store)
        setReading(false)
      })
    refreshing.current.set(store, update)
    return update
  }
  function refresh() {
    pop("")
    setContext(null)
    void refreshKind(false)
    void refreshKind(true)
  }
  function aux(n: number) {
    if (n === 1)
      invoke<{ name: string; path: string; scope: string }[]>("startup_files")
        .then(setShortcuts)
        .catch(() => setShortcuts([]))
    const f =
      n === 1
        ? invoke<Launch[]>("startup_list").then(setStarts)
        : n === 3
          ? invoke<Finding[]>("vault").then(setVault)
          : n === 4
            ? invoke<Log[]>("history").then(setLogs)
            : null
    f?.catch((e) => notify(String(e)))
  }
  function browse(n: number, tools = false) {
    if (n === 2 && !tools && scan?.request.direct && scan.request.from === 2 && page !== postPage) {
      go(postPage)
      return
    }
    if (n === 2 && (tools !== filesTab || page === 2 || scan?.request.direct)) {
      setScan(null)
      setFilesTab(tools)
    } else if (n === 2) {
      // Reopening a report from the sidebar should return to recent scans.
      setScan((last) => last && { ...last, request: { ...last.request, from: 2 } })
    }
    go(n)
  }
  function go(n: number) {
    notify("")
    setPage(n)
    pop("")
    setFilter("")
    markFiles([])
    aux(n)
  }
  async function loadWatch() {
    try {
      const state = await invoke<WatchState>("watch_state")
      setWatch(state)
    } catch (error) {
      notify(String(error))
    }
  }
  function watchAction(action: keyof typeof watchLabels) {
    void work(
      watchLabels[action],
      async () => {
        if (action === "start") {
          const active = await invoke<WatchSummary>("watch_start")
          setWatch({ active, report: watch?.report ?? null })
        } else if (action === "finish") {
          const report = await invoke<WatchReport>("watch_finish")
          setWatch({ report, active: null })
          refresh()
        } else if (action === "verify" && watch?.report) {
          const report = await invoke<WatchReport>("watch_verify", { id: watch.report.id })
          setWatch({ report, active: null })
        } else if (action === "verify") {
          throw t("Rapport indisponible.", "Report unavailable.")
        } else {
          await invoke("watch_cancel")
          setWatch({ active: null, report: watch?.report ?? null })
        }
      },
      (message) => {
        notify(message)
        void loadWatch()
      },
    )
  }
  useEffect(() => {
    refresh()
    void invoke<Finding[]>("vault").then(rows => {
      if (rows.some(f => f.category === "Récupération")) {
        setVault(rows)
        notify(t("Sauvegarde incomplète dans Récupération.", "Incomplete backup in Recovery."))
      }
    }).catch(e => notify(String(e)))
    void loadWatch()
    const mq = matchMedia("(prefers-color-scheme: dark)")
    mq.onchange = () => setSystemDark(mq.matches)
    return () => {
      mq.onchange = null
    }
  }, [])
  useEffect(() => {
    if (diagnostic) return
    try {
      localStorage.setItem("prefs", JSON.stringify(pref))
    } catch {
      notify(t("Réglages non enregistrés.", "Couldn’t save settings."))
    }
  }, [pref, diagnostic])
  useEffect(() => {
    if (!diagnostic || loading || storeLoading) return
    async function reportDiagnostic() {
      let complete = !storeError
      try {
        const results = await Promise.all([
          invoke("startup_list"),
          invoke("startup_files"),
          invoke<ScanReport>("scan", {
            id: null,
            query: null,
            mode: "standard",
            source: null,
            days: 90,
            types: null,
          }),
        ])
        complete =
          complete && results.slice(0, 2).every(Array.isArray) && Array.isArray(results[2].hits)
      } catch {
        complete = false
      }
      await invoke("rendered", {
        rows: document.querySelectorAll(".entry").length,
        complete,
      })
    }
    void reportDiagnostic().catch(() => {})
  }, [diagnostic, loading, storeLoading, storeError])
  useEffect(() => {
    if (!toast) return
    const id = setTimeout(() => notify(""), 4800)
    return () => clearTimeout(id)
  }, [toast])
  useEffect(() => {
    if (list.current) list.current.scrollTop = 0
  }, [term, group, sort, reverse, match, statusFilter, field])
  useEffect(() => {
    anchor.current = ""
    setContext(null)
  }, [shown, page])
  const popupTrigger = useRef<HTMLDivElement>(null)
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (e.key === "F5") {
        e.preventDefault()
        if (modal || busy || countdown || e.repeat) return
        if (currentScan) void loadScan(currentScan)
        else if (page === 0) void refresh()
        else aux(page)
        return
      }
      if (e.key === "Escape" && countdown) {
        cancelTarget.current = true
        setCount(0)
        return
      }
      if (e.key === "Escape" && context) {
        setContext(null)
        contextOrigin.current?.focus({ preventScroll: true })
        return
      }
      if (e.key === "Escape" && interrupt) {
        cancelMeasurement()
        return
      }
      if (modal || busy) return
      if (e.key === "Escape" && popup) {
        e.preventDefault()
        popupTrigger.current?.querySelector("button")?.focus({ preventScroll: true })
        pop("")
        return
      }
      if (e.key === "Escape" && currentScan) {
        closeScan()
        return
      }
      if (
        e.ctrlKey &&
        e.key.toLowerCase() === "a" &&
        page === 0 &&
        !(e.target instanceof HTMLInputElement)
      ) {
        e.preventDefault()
        anchor.current = ""
        setBatch(shown.filter((a) => !a.protected).map((a) => a.id))
        return
      }
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault()
        document.querySelector<HTMLInputElement>(".search input")?.focus()
      }
      if (e.key === "Escape") {
        if (selected) select("")
        else if (match) setMatch(null)
        else {
          search("")
          setBatch([])
        }
      }
    }
    window.addEventListener("keydown", key)
    return () => window.removeEventListener("keydown", key)
  }, [
    popup,
    selected,
    page,
    busy,
    modal,
    countdown,
    match,
    currentScan,
    shown,
    context,
    queue,
    status,
  ])
  async function identify(file: boolean, pointer = false) {
    pop("")
    cancelTarget.current = false
    if (!file && !pointer) {
      for (let i = 4; i > 0; i--) {
        setCount(i)
        await new Promise((r) => setTimeout(r, 1000))
        if (cancelTarget.current) return
      }
      setCount(0)
    }
    await work(t("Identification", "Identifying app"), async () => {
      const v = await invoke<{ path: string; ids: string[] } | null>("identify", {
        file,
        pointer,
      })
      if (!v) return
      const ids = v.ids.filter((id) => {
        const before = catalog.find((a) => a.id === id)
        return (
          before &&
          sameInstallation(
            before,
            inventories.current.get(before.kind === "Store")?.find((a) => a.id === id),
          )
        )
      })
      go(0)
      filterStatus("all")
      setField("all")
      setMatch({ path: v.path, ids })
      setGroup(0)
      search("")
      select(ids.length === 1 ? ids[0] : "")
      setBatch([])
    })
  }
  function closeScan() {
    setScan(null)
    markFiles([])
    if (currentScan?.direct && currentScan.from === 2) {
      go(2)
      return
    }
    if (currentScan?.review) {
      chooseScan(currentScan.review)
      return
    }
    if (
      currentScan?.removed &&
      status.length > 1 &&
      queue.some((a) => a.receipt === currentScan.fields.receipt)
    ) {
      go(0)
      show("result")
    } else if (currentScan?.direct || currentScan?.from === 0) {
      if (currentScan.direct) search("")
      go(0)
    }
  }
  function loadScan(request: ScanRequest) {
    if (!request.direct || request.fields.receipt !== currentScan?.fields.receipt)
      setDetails(false)
    markFiles([])
    setResultError("")
    return work(
      request.direct ? scanLabel(request.mode) : t("Analyse en cours", "Scanning"),
      async () => {
        if (request.removed && !request.fields.receipt)
          throw t(
            "Retrait non vérifié. Analyse indisponible.",
            "Can’t scan because removal hasn’t been verified.",
          )
        if (request.app) {
          const store = request.app.kind === "Store"
          if (
            request.removed &&
            (modal === "postScan" || modal === "result" || currentScan?.direct) &&
            !inventories.current.has(store)
          )
            await refreshKind(store)
          else await refreshing.current.get(store)
          const current = inventories.current.get(store)
          if (!current)
            throw t(
              "Inventaire indisponible. Actualisez la liste.",
              "App list unavailable. Refresh and try again.",
            )
          if (!scanMatchesInventory(request.app, current, !!request.removed))
            throw t(
              "L’installation a changé. Vérifiez la liste des applications.",
              "The installation changed. Check the app list.",
            )
        }
        const { hits, incomplete, localFolders } = await invoke<ScanReport>("scan", {
          id: null,
          query: null,
          source: null,
          days: 7,
          types: null,
          ...request.fields,
          mode: request.mode,
        })
        setScan((previous) => ({
          request: { from: page, ...request },
          ...(request.direct && previous?.request.direct &&
            previous.request.fields.receipt === request.fields.receipt
            ? { recycled: previous.recycled, quarantined: previous.quarantined }
            : {}),
          hits: request.fields.preview ? hits.map((hit) => ({ ...hit, movable: false })) : hits,
          incomplete,
          localFolders,
          revision: (previous?.revision ?? 0) + 1,
        }))
        setFilesTab(!request.app && !request.fields.query)
        go(request.direct ? postPage : 2)
      },
      (message) => {
        if (currentScan || request.direct) {
          if (request.direct) go(postPage)
          // Never leave stale movable results behind after an unsuccessful rescan.
          setScan((previous) => ({
            request: { from: page, ...request },
            hits: [],
            revision: (previous?.revision ?? 0) + 1,
            error: message,
          }))
          return
        }
        setScan(null)
        if (modal === "postScan") {
          setResultError(localize(message))
          show("postScan")
        } else if (request.removed) {
          setResultError(request.title + " — " + localize(message))
          show("result")
        } else notify(message)
      },
    )
  }
  function analyze(a: QueueItem, mode: Mode = pref.mode, removed = false, batchResult = false) {
    return loadScan({
      title: a.name,
      app: a,
      mode,
      removed,
      direct: removed && !batchResult,
      from: currentScan?.fields.receipt && currentScan.fields.receipt === a.receipt
        ? currentScan.from
        : page,
      allowManual: manualReview(a),
      fields: removed ? { id: a.id, receipt: a.receipt } : { id: a.id },
    })
  }
  function chooseScan(target: ScanTarget) {
    setResultError("")
    setStillListed(false)
    setScanChoice(target)
    show("postScan")
  }
  function startScan(mode: "standard" | "deep") {
    if (!scanChoice) return
    show("")
    const { name, removal, preview } = scanChoice
    if (preview) {
      void loadScan({
        title: preview.name,
        mode,
        app: preview,
        review: scanChoice,
        fields: { id: preview.id, preview: true },
      })
    } else if (removal) {
      void analyze({ ...removal.app, receipt: removal.receipt }, mode, true)
    } else {
      // Older activity is only a name suggestion. Never reconstruct a receipt or app ID.
      clean("manual", mode, name)
    }
  }
  function clean(
    scope: Source,
    mode: Mode,
    query?: string,
    days?: number,
    types?: string[],
    target?: string,
  ) {
    return loadScan({
      title: query || scanLabels[scope],
      mode,
      fields: {
        query: query ?? null,
        target,
        source: ["manual", "temp"].includes(scope) ? null : scope,
        days: days ?? 7,
        types: types ?? null,
      },
    })
  }
  function checkpoint() {
    return work(t("Création du point de restauration", "Creating restore point"), async () => {
      await invoke("checkpoint")
      notify(t("Point de restauration vérifié.", "Restore point verified."))
    })
  }
  function guideGame(game: AppInfo, failed = false) {
    setGuided({ game, failed })
    show("battleNet")
  }
  function ask(items: AppInfo[], options = false) {
    if (!items.length || busy) return
    setContext(null)
    if (items.some((a) => refreshing.current.has(a.kind === "Store"))) {
      notify(t("Actualisation en cours.", "Refreshing."))
      return
    }
    setPoint(pref.checkpoint)
    setBatchMode(pref.mode === "deep" ? "deep" : "standard")
    setResultError("")
    setQueue(uninstallOrder(items))
    setStatus([])
    const games = battleNetGames(items, catalog)
    if (items.length === 1 && isWow(items[0]) && !options && !pref.checkpoint)
      return guideGame(items[0])
    // The Rust command revalidates the target and shows the trusted native
    // confirmation. Reserve the extra sheet for choices and special warnings.
    if (
      items.length > 1 ||
      options ||
      pref.checkpoint ||
      games.length ||
      uninstallNotes(items, catalog).length
    )
      show("uninstall")
    else void remove(items, false)
  }
  async function recheckUninstall(automatic = false) {
    if (busy || checking.current || !scanChoice?.preview) return
    if (!scanChoice.pending && (automatic || !externalApp)) return
    checking.current = true
    const { preview: app, pending: token } = scanChoice
    setProbing(true)
    setResultError("")
    if (!automatic) setStillListed(false)
    try {
      if (!token) {
        const absent = await invoke<boolean>("check_external_removal", { id: app.id })
        await refreshKind(false)
        const current = inventories.current.get(false)
        if (!current) throw t("Inventaire indisponible.", "App list unavailable.")
        if (absent && scanMatchesInventory(app, current, true)) {
          chooseScan({ name: app.name, external: "app" })
        } else if (
          !absent &&
          current.filter((a) => a.id === app.id).length === 1 &&
          scanMatchesInventory(app, current, false)
        ) {
          setStillListed(true)
          setScanChoice({ name: app.name, preview: app })
        } else {
          setResultError(
            t(
              "La liste a changé. Sélectionnez à nouveau l’application.",
              "The list changed. Select the app again.",
            ),
          )
        }
        return
      }
      const { gone, restart, receipt } = await invoke<UninstallResult>("recheck_uninstall", {
        id: app.id,
        pending: token,
      })
      if (gone && !restart && receipt?.trim()) {
        setPending(null)
        setScan(null)
        markFiles([])
        setFilesTab(false)
        await refreshKind(app.kind === "Store")
        void returnFromUninstaller()
        const removal = { app, receipt }
        chooseScan({ name: app.name, completed: true, removal })
      } else if (gone || restart) {
        setPending(null)
        setScanChoice({ name: app.name, preview: app })
        setResultError(t("Retrait non vérifié.", "Removal not verified."))
      } else if (!automatic) {
        setStillListed(true)
      }
    } catch (error) {
      const message = String(error)
      if (
        message.startsWith("Vérification expirée") ||
        message.startsWith("L’application a changé")
      ) {
        setPending(null)
        setScanChoice({ name: app.name, preview: app })
        await refreshKind(app.kind === "Store")
      }
      setResultError(localize(message))
    } finally {
      checking.current = false
      setProbing(false)
    }
  }
  async function remove(items: AppInfo[], createPoint: boolean) {
    stopAfterCurrent.current = false
    show("")
    if (createPoint) {
      setBusy(t("Création du point de restauration", "Creating restore point"))
      try {
        await invoke("checkpoint")
      } catch (e) {
        setBusy("")
        setStatus([
          localize(String(e)),
          t("Aucune désinstallation lancée.", "No uninstallers started."),
        ])
        show("blocked")
        return
      }
    }
    const removed: QueueItem[] = []
    let unconfirmed: ScanTarget | null = null
    let nativeFailure = ""
    const attempted = new Set<boolean>()
    const report: string[] = []
    let interrupted = false
    for (const [index, a] of items.entries()) {
      setBusy(
        (items.length > 1 ? index + 1 + " / " + items.length + " · " : "") +
          t("Désinstallation de ", "Uninstalling ") +
          a.name,
      )
      setCanStop(index + 1 < items.length)
      try {
        const store = a.kind === "Store"
        const current = inventories.current.get(store)
        if (
          refreshing.current.has(store) ||
          !current ||
          !scanMatchesInventory(a, current, false)
        )
          throw t(
            "L’installation a changé. Vérifiez la liste des applications.",
            "The installation changed. Check the app list.",
          )
        attempted.add(store)
        setPending(null)
        const {
          gone,
          restart,
          receipt,
          pending: token,
        } = await invoke<UninstallResult>("uninstall", {
          id: a.id,
        })
        if (!gone && !restart) {
          unconfirmed = {
            name: a.name,
            preview: a,
            pending: token || undefined,
          }
        }
        const message = gone
          ? t("Entrée retirée de Windows.", "Removed from the Windows app list.")
          : t("Toujours répertoriée dans Windows.", "Still listed in Windows.")
        report.push(
          a.name +
            " — " +
            message +
            (restart ? t(" Redémarrage demandé.", " Restart requested.") : ""),
        )
        if (gone && !restart) {
          if (receipt?.trim()) removed.push({ ...a, receipt })
          else
            report.push(
              a.name +
                t(
                  " — Analyse indisponible. Référence de désinstallation manquante.",
                  " — Can’t scan without an uninstall record.",
                ),
            )
        }
        interrupted = restart || !gone || stopAfterCurrent.current
      } catch (e) {
        if (items.length === 1 && String(e) === "Désinstallation annulée.") {
          setBusy("")
          setQueue([])
          await refreshKind(a.kind === "Store")
          return
        }
        if (items.length === 1 && attempted.has(false) && typeof e === "string")
          nativeFailure = e
        const explanation =
          isWow(a) && e === blizzardGameRedirect
            ? t("Désinstallez ce jeu dans Battle.net.", "Uninstall this game in Battle.net.")
            : localize(String(e))
        report.push(a.name + " — " + explanation)
        interrupted = true
      }
      if (interrupted) {
        const left = items.length - index - 1
        if (left > 0)
          report.push(
            left === 1
              ? t("Une désinstallation non lancée.", "One uninstall skipped.")
              : left + t(" désinstallations non lancées.", " uninstalls skipped."),
          )
        break
      }
    }
    setCanStop(false)
    setBusy(t("Vérification du retrait", "Checking removal"))
    await Promise.all(Array.from(attempted, refreshKind))
    if (nativeFailure)
      unconfirmed = failedPreview(items[0], inventories.current.get(false), nativeFailure, t)
    setBatch([])
    select("")
    setStatus(report)
    setBusy("")
    setQueue(removed)
    if (unconfirmed && !unconfirmed.failure) setPending(unconfirmed)
    if (removed.length || unconfirmed) {
      setScan(null)
      markFiles([])
      setFilesTab(false)
    }
    void returnFromUninstaller()
    if (
      unconfirmed?.preview &&
      isWow(unconfirmed.preview) &&
      (nativeFailure === blizzardGameRedirect || (unconfirmed.failure && unconfirmed.preview.missing))
    ) {
      guideGame(unconfirmed.preview, true)
    } else if (unconfirmed && items.length === 1) {
      chooseScan(unconfirmed)
    } else if (!interrupted && removed.length === 1 && items.length === 1) {
      setMatch(null)
      const item = removed[0]
      if (item.receipt)
        chooseScan({
          name: item.name,
          completed: true,
          removal: { app: item, receipt: item.receipt },
        })
    } else show("result")
  }
  function change(restore: boolean, marked: Finding[], purge = false) {
    const selection = !!(currentScan?.app || currentScan?.fields.query) && !restore && !purge
    const systemBin = !restore && marked.some((a) => a.systemBin)
    work(
      selection || systemBin ? t("Suppression en cours", "Removing items") : purge
        ? t("Suppression définitive", "Deleting permanently")
        : restore
          ? t("Restauration", "Restoring")
          : t("Mise en quarantaine", "Moving to quarantine"),
      async () => {
        const result = await invoke<{ done: string[]; denied?: string[]; errors: string[]; cancelled?: boolean }>("change_files", {
          ids: marked.map((a) => a.id),
          restore,
          purge,
          ...(selection ? { selection: true } : {}),
        })
        if (result.cancelled && !result.done.length && !result.errors.length && !result.denied?.length) return
        const completed = new Set(result.done)
        if (selection && completed.size) setDetails(false)
        const recycled = marked.filter((item) => item.systemBin && completed.has(item.id)).length
        if (marked.some((a) => a.category === "Registre") && result.done.length) refresh()
        if (restore) aux(3)
        else
          setScan((old) => old && {
            ...old,
            hits: afterRemoval(old.hits, completed),
            denied: [...new Set([...(old.denied || []), ...(result.denied || [])])].filter(
              (id) => !result.done.includes(id),
            ),
            quarantined: (old.quarantined || 0) + result.done.length - recycled,
            recycled: (old.recycled || 0) + recycled,
          })
        markFiles((marks) => marks.filter((id) => !completed.has(id) && !result.denied?.includes(id)))
        if (result.cancelled && result.done.length && !currentScan?.direct) {
          const label = purge ? t("Suppression définitive", "Permanent deletion") : restore ? t("Restauration", "Restore") : t("Suppression", "Removal")
          notify(t(
            label + " · " + result.done.length + " sur " + marked.length,
            label + " · " + result.done.length + " of " + marked.length,
          ))
        } else if (result.done.length && !currentScan?.direct)
          notify(
            result.done.length +
              " " +
              (result.done.length === 1 ? t("élément", "item") : t("éléments", "items")) +
              " · " +
              (systemBin && marked.some((a) => a.systemBin && result.done.includes(a.id))
                ? marked.some((a) => !a.systemBin && result.done.includes(a.id))
                  ? t("Corbeille et quarantaine", "Recycle Bin and quarantine")
                  : t("Corbeille", "Recycle Bin")
                : purge
                ? t("Suppression définitive", "Permanently deleted")
                : restore
                  ? t("Restauration terminée", "Restored")
                  : t("En quarantaine", "Quarantined")),
          )
        if (result.errors.length) {
          setFileErrors(result.errors.map(localize))
          show("errors")
        }
      },
    )
  }
  function menu(id: string, trigger: ReactNode, children: ReactNode) {
    return (
      <div className="menuWrap" onClick={(e) => e.stopPropagation()}>
        <div
          ref={popup === id ? popupTrigger : null}
          onClick={() => pop(popup === id ? "" : id)}
        >
          {trigger}
        </div>
        {popup === id && <div className="menu">{children}</div>}
      </div>
    )
  }
  function reportMenu(source: "catalog" | "results" | "vault" | "watch", ids: string[]) {
    if (!ids.length) return null
    const columns = (Object.keys(labels) as Column[]).filter((k) => pref.columns[k])
    return menu(
      "report",
      <Btn title={t("Exporter la liste", "Export list")} icon={Download} action={() => {}} />,
      <>
        {["csv", "html", "txt"].map((format, i) => (
          <button
            key={format}
            onClick={() =>
              work(t("Export", "Exporting"), async () => {
                const message = await invoke<string>("export_list", {
                  ids,
                  format,
                  source,
                  columns,
                })
                if (message) notify(message)
              })
            }
          >
            {
              [
                t("Tableur (.csv)", "Spreadsheet (.csv)"),
                t("Page web (.html)", "Web page (.html)"),
                t("Texte (.txt)", "Text (.txt)"),
              ][i]
            }
          </button>
        ))}
      </>,
    )
  }
  function flip(k: Column) {
    if (sort === k) setRev(!reverse)
    else {
      setSort(k)
      setRev(k === "bytes" || k === "when")
    }
  }
  function resetTerms() {
    filterStatus("all")
    setField("all")
    setMatch(null)
    search("")
    setGroup(0)
    setBatch([])
    select("")
  }
  function showRelated(title: string, apps: AppInfo[]) {
    show("")
    go(0)
    resetTerms()
    setMatch({ path: title, ids: apps.map((app) => app.id) })
  }
  const available = shown.filter((a) => !a.protected)
  const chosen = available.filter((a) => batch.includes(a.id))
  const chooseAll = available.length > 0 && chosen.length === available.length
  const pageTitle = currentScan
    ? currentScan.app || currentScan.fields.query
      ? currentScan.title
      : localize(currentScan.title)
    : page === 2 && filesTab
      ? t("Fichiers et caches", "Files and caches")
      : nav[page][0]
  const columnTitle = (k: Column) =>
    k === "when" ? t("Installation", "Installed") : localize(labels[k])
  return (
    <div
      id="shell"
      className={(dark ? "dark" : "light") + (pref.dense ? " dense" : "")}
      onClick={() => {
        pop("")
        setContext(null)
      }}
      onScrollCapture={() => setContext(null)}
      onContextMenu={(e) => {
        if (!(e.target instanceof HTMLInputElement)) e.preventDefault()
      }}
    >
      <aside inert={!!busy || countdown > 0 || switching}>
        <div className="brand" data-tauri-drag-region>
          <img alt="" src={mark} />
          Plume
        </div>
        <nav>
          {[0, 2, 3, 4, 5, ...(watch?.active ? [watchPage] : [])].map((i) => {
            const [name, Icon] = nav[i]
            return (
              <React.Fragment key={i}>
                {i === 4 && <hr />}
                <button
                  className={
                    (inTools && !(page === watchPage && watch?.active) ? 5 : page === postPage ? (currentScan?.from === 2 ? 2 : 0) : page) === i
                      ? "current"
                      : ""
                  }
                  onClick={() => browse(i)}
                >
                  <Icon />
                  {i === watchPage ? t("Suivi en cours", "Tracking in progress") : name}
                  {i === watchPage && <span className="watchDot" aria-hidden="true" />}
                </button>
              </React.Fragment>
            )
          })}
          {updates.offer && (
            <button className="newRelease" onClick={() => show("updates")}>
              <Download />
              Plume {updates.offer.version}
            </button>
          )}
        </nav>
        <div className="asidefoot">
          <button className={page === 6 ? "current" : ""} onClick={() => go(6)}>
            <Settings2 />
            {t("Réglages", "Settings")}
          </button>
          <Btn
            title={dark ? t("Thème clair", "Light theme") : t("Thème sombre", "Dark theme")}
            action={() => settings({ theme: dark ? "light" : "dark" })}
            icon={dark ? Sun : Moon}
            style="flat"
          />
        </div>
      </aside>
      <main inert={!!busy || countdown > 0}>
        <div
          className="caption"
          data-tauri-drag-region
          onDoubleClick={() => win.toggleMaximize()}
        >
          <button
            aria-pressed={pin}
            title={
              pin
                ? t("Détacher la fenêtre", "Unpin window")
                : t("Toujours au premier plan", "Always on top")
            }
            onClick={async () => {
              try {
                await win.setAlwaysOnTop(!pin)
                setPin(!pin)
              } catch {
                notify(t("Épinglage indisponible.", "Couldn’t pin window."))
              }
            }}
          >
            {pin ? <PinOff /> : <Pin />}
          </button>
          <button title={t("Réduire", "Minimize")} onClick={() => win.minimize()}>
            <Minus />
          </button>
          <button
            title={t("Agrandir ou restaurer", "Maximize or restore")}
            onClick={() => win.toggleMaximize()}
          >
            <Square />
          </button>
          <button title={t("Fermer Plume", "Close Plume")} onClick={() => win.close()}>
            <X />
          </button>
        </div>
        <div className="heading row">
          {!currentScan && inTools && (
            <Btn
              icon={ArrowLeft}
              title={t("Retour aux outils", "Back to tools")}
              action={() => go(5)}
            />
          )}
          {currentScan && !simpleResults && !(currentScan.direct && scan?.error) && (
            <Btn icon={ArrowLeft} label={t("Retour", "Back")} action={closeScan} />
          )}
          {currentScan?.fields.preview ? (
            <div className="removedTitle previewTitle">
              <h1 title={pageTitle}>{pageTitle}</h1>
              <small role="status">
                <ShieldCheck />
                {t("Application toujours répertoriée · suppression bloquée", "Still listed · removal unavailable")}
              </small>
            </div>
          ) : currentScan?.removed ? (
            <div className="removedTitle">
              <h1 title={pageTitle}>{pageTitle}</h1>
              <small role="status">
                <Check />
                {currentScan.direct ? t("Désinstallation terminée", "Uninstall complete")
                  : t("Entrée retirée de Windows", "Removed from the Windows app list")}
              </small>
            </div>
          ) : (
            <h1 title={pageTitle}>{pageTitle}</h1>
          )}
          <i />
          {currentScan && simpleResults && !scan?.error && (
            <div className="row scanControls">
              {!!scan?.hits.length && (
                <Btn label={t("Détails", "Details")} action={() => setDetails(true)} />
              )}
              {!suggestAdvanced && (
                <Btn label={t("Changer de mode", "Change mode")} icon={ScanLine}
                  action={() => {
                    const { app, fields, mode } = currentScan
                    if (app && fields.receipt)
                      chooseScan({ name: app.name, completed: true, removal: { app, receipt: fields.receipt },
                        lastMode: mode === "deep" ? "deep" : "standard" })
                  }} />
              )}
              <Btn title={t("Réanalyser · F5", "Scan again · F5")} icon={RefreshCw}
                action={() => loadScan(currentScan)} />
            </div>
          )}
          {currentScan && !simpleResults && !(currentScan.direct && scan?.error) && (
            <div className="row scanControls">
              {directItems && currentScan.mode !== "force" && (
                <Btn label={t("Liste", "List")} action={() => {
                  const { regular, individual } = directItems
                  const visible = new Set([...regular, ...individual].map(item => item.id))
                  markFiles(previous => previous.filter(id => visible.has(id)))
                  setDetails(false)
                }} />
              )}
              {(currentScan.app || currentScan.fields.query) && (
                <select
                  aria-label={t("Mode de recherche", "Scan mode")}
                  value={currentScan.mode}
                  onChange={(e) => loadScan({ ...currentScan, mode: e.target.value as Mode })}
                >
                  <option value="standard">Normal</option>
                  <option value="deep">{t("Avancé", "Advanced")}</option>
                  {(currentScan.allowManual || currentScan.fields.target) && (
                    <option value="force">{t("Retrait manuel", "Manual removal")}</option>
                  )}
                </select>
              )}
              <Btn
                title={t("Réanalyser · F5", "Scan again · F5")}
                icon={RefreshCw}
                action={() => loadScan(currentScan)}
              />
            </div>
          )}
          {page === 0 && (
            <>
              {menu(
                "identify",
                <Btn
                  label={t("Identifier", "Identify")}
                  icon={Crosshair}
                  title={t("Identifier une application", "Identify an app")}
                  action={() => {}}
                />,
                <>
                  <button
                    className="dragTarget"
                    title={t(
                      "Maintenez la cible et relâchez-la sur une fenêtre",
                      "Drag the target onto a window and release",
                    )}
                    onPointerDown={(e) => {
                      if (e.button === 0) e.currentTarget.setPointerCapture(e.pointerId)
                    }}
                    onPointerUp={(e) => {
                      if (!e.currentTarget.hasPointerCapture(e.pointerId)) return
                      const el = e.currentTarget
                      e.currentTarget.releasePointerCapture(e.pointerId)
                      if (!el.contains(document.elementFromPoint(e.clientX, e.clientY)))
                        identify(false, true)
                      else identify(false)
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") identify(false)
                    }}
                  >
                    <MousePointer2 />
                    {t("Glisser sur une fenêtre", "Drag onto a window")}
                  </button>
                  <button onClick={() => identify(false)}>
                    <Crosshair />
                    {t("Cibler une fenêtre", "Select a window")}
                  </button>
                  <button onClick={() => identify(true)}>
                    <FileSearch />
                    {t("Choisir un fichier .exe", "Choose an .exe file")}
                  </button>
                </>,
              )}
              {reportMenu(
                "catalog",
                shown.map((a) => a.id),
              )}
            </>
          )}
          {page === 1 && (
            <Btn
              title={t("Ouvrir le dossier de démarrage", "Open startup folder")}
              icon={FolderOpen}
              action={() => tool("startupFolder")}
            />
          )}
          {page === 3 && (
            <>
              <Btn label={tutorialLabel} icon={CirclePlay} action={() => show("tutorial")} />
              <Btn
                title={t("Ouvrir le dossier", "Open folder")}
                icon={FolderOpen}
                action={() => tool("vault")}
              />
            </>
          )}
          {[0, 1, 3, 4].includes(page) && (
            <Btn
              title={t("Actualiser · F5", "Refresh · F5")}
              style={page === 0 && (loading || storeLoading) ? "rotating" : ""}
              icon={RefreshCw}
              action={() => (page === 0 ? refresh() : aux(page))}
            />
          )}
        </div>
        {page === 0 && (
          <>
            <div className="filters row">
              <SearchBox
                term={term}
                set={(s) => {
                  search(s)
                  setBatch([])
                  select("")
                }}
                hint={
                  field === "all"
                    ? t("Rechercher une application", "Search apps")
                    : t("Rechercher", "Search")
                }
                leading={menu(
                  "field",
                  <button
                    className="searchField"
                    title={t("Champ de recherche", "Search field")}
                    aria-label={t("Champ de recherche", "Search field")}
                    aria-expanded={popup === "field"}
                  >
                    {field === "all" ? <Search /> : localize(searchFields[field])}
                    <ChevronDown />
                  </button>,
                  (Object.keys(searchFields) as SearchField[]).map((key) => (
                    <button
                      key={key}
                      aria-pressed={field === key}
                      onClick={(event) => {
                        setField(key)
                        setBatch([])
                        select("")
                        pop("")
                        event.currentTarget.closest(".search")?.querySelector("input")?.focus()
                      }}
                    >
                      <Check style={{ opacity: field === key ? 1 : 0 }} />
                      {localize(searchFields[key])}
                    </button>
                  )),
                )}
              />
              <i />
              <div className="seg">
                {[t("Toutes", "All"), t("Classiques", "Desktop"), "Microsoft Store"].map(
                  (n, i) => (
                    <button
                      key={i}
                      aria-pressed={group === i}
                      className={group === i ? "on" : ""}
                      onClick={() => {
                        setGroup(i)
                        setBatch([])
                        select("")
                      }}
                    >
                      {n}
                      {i === 2 && storeLoading && <LoaderCircle className="spin" />}
                    </button>
                  ),
                )}
              </div>
              {menu(
                "status",
                <Btn
                  title={t("Filtrer par état", "Filter by status")}
                  icon={ListFilter}
                  action={() => {}}
                />,
                (Object.keys(statusLabels) as AppStatus[]).map((state) => (
                  <button
                    key={state}
                    aria-pressed={statusFilter === state}
                    onClick={() => {
                      filterStatus(state)
                      setBatch([])
                      select("")
                      pop("")
                    }}
                  >
                    <Check style={{ opacity: statusFilter === state ? 1 : 0 }} />
                    {localize(statusLabels[state])}
                  </button>
                )),
              )}
              <Btn
                title={
                  pref.layout === "grid"
                    ? t("Vue liste", "List view")
                    : t("Vue mosaïque", "Grid view")
                }
                icon={pref.layout === "grid" ? List : Grid2X2}
                action={() => settings({ layout: pref.layout === "grid" ? "list" : "grid" })}
              />
              {menu(
                "cols",
                <Btn title={t("Colonnes", "Columns")} icon={Columns3} action={() => {}} />,
                <>
                  {(Object.keys(labels) as Column[]).slice(1).map((k) => (
                    <button
                      key={k}
                      onClick={() =>
                        settings({ columns: { ...pref.columns, [k]: !pref.columns[k] } })
                      }
                    >
                      <Check style={{ opacity: pref.columns[k] ? 1 : 0 }} />
                      {columnTitle(k)}
                    </button>
                  ))}
                  <hr />
                  <button onClick={() => settings({ dense: !pref.dense })}>
                    <Check style={{ opacity: pref.dense ? 1 : 0 }} />
                    {t("Vue compacte", "Compact view")}
                  </button>
                </>,
              )}
            </div>
            {statusFilter !== "all" && (
              <div className="strip row">
                <ListFilter />
                {localize(statusLabels[statusFilter])}
                <i />
                <Btn
                  title={t("Retirer le filtre", "Clear filter")}
                  icon={X}
                  action={() => {
                    filterStatus("all")
                    setBatch([])
                  }}
                  style="flat tiny"
                />
              </div>
            )}
            {match && (
              <div className="strip row">
                <Crosshair />
                <span className="ellipsis" title={match.path}>
                  {match.path}
                </span>
                <i />
                <Btn label={t("Tout afficher", "Show all")} action={resetTerms} style="flat" />
              </div>
            )}
            {storeError && (
              <div className="strip row">
                <TriangleAlert />
                {t(
                  "Inventaire Microsoft Store indisponible",
                  "Microsoft Store app list unavailable",
                )}
                <i />
                <Btn label={t("Réessayer", "Retry")} action={refresh} style="flat" />
              </div>
            )}
            <section
              className={
                "browser " +
                (pref.layout === "grid" ? "mosaic " : "") +
                (active ? "inspecting" : "")
              }
            >
              <div className="sheet">
                <div style={rowsStyle} className="grid head">
                  <CheckBox
                    label={t(
                      "Sélectionner les applications désinstallables",
                      "Select all removable apps",
                    )}
                    checked={chooseAll}
                    set={() => {
                      anchor.current = ""
                      setBatch(chooseAll ? [] : available.map((x) => x.id))
                    }}
                  />
                  {columns.map((k) => (
                    <button
                      className={k}
                      key={k}
                      onClick={() => flip(k)}
                      title={
                        k === "bytes"
                          ? t("Taille déclarée par l’éditeur", "Size reported by the publisher")
                          : columnTitle(k)
                      }
                    >
                      {columnTitle(k)}
                      {sort === k && (reverse ? <ArrowDown /> : <ArrowUp />)}
                    </button>
                  ))}
                </div>
                <div className="scroll" ref={list}>
                  {!shown.length ? (
                    <Empty icon={loading || storeLoading ? LoaderCircle : Search}>
                      {loading || storeLoading
                        ? t("Lecture de Windows…", "Reading app list…")
                        : match
                          ? t("Aucune installation associée", "No matching installation")
                          : t("Aucune application trouvée", "No apps found")}
                      {!loading && !storeLoading && (
                        <Btn label={t("Réinitialiser", "Reset")} action={resetTerms} />
                      )}
                    </Empty>
                  ) : (
                    shown.map((a) => (
                      <div
                        onContextMenu={(e) => {
                          e.preventDefault()
                          const origin =
                            e.currentTarget.querySelector<HTMLButtonElement>(".entryHit")
                          if (origin) openContext(a, origin, e.clientX, e.clientY)
                        }}
                        key={a.id}
                        style={rowsStyle}
                        className={
                          "grid entry " +
                          (batch.includes(a.id)
                            ? "checked"
                            : active?.id === a.id && !chosen.length
                              ? "selected"
                              : "")
                        }
                        onClick={(e) => {
                          if (e.shiftKey) {
                            if (!a.protected) checkApp(a.id, true)
                          } else select(active?.id === a.id ? "" : a.id)
                        }}
                      >
                        {!a.protected ? (
                          <CheckBox
                            checked={batch.includes(a.id)}
                            label={t("Sélectionner ", "Select ") + a.name}
                            set={(shift) => checkApp(a.id, shift)}
                          />
                        ) : (
                          <span
                            className="locked"
                            title={
                              a.missing
                                ? t("Désinstalleur introuvable", "Uninstaller not found")
                                : t("Géré par Windows", "Managed by Windows")
                            }
                          >
                            {a.missing ? <TriangleAlert /> : <ShieldCheck />}
                          </span>
                        )}
                        {columns.map((k) =>
                          k === "name" ? (
                            <div className="name" key={k}>
                              <Logo item={a} />
                              <div className="ntext">
                                <button
                                  className="entryHit ellipsis"
                                  title={a.name}
                                  aria-pressed={a.id === active?.id}
                                  aria-label={t("Détails de ", "Details for ") + a.name}
                                  aria-haspopup="menu"
                                  onKeyDown={(e) => {
                                    if (
                                      (e.key === "F10" && e.shiftKey) ||
                                      e.key === "ContextMenu"
                                    ) {
                                      e.preventDefault()
                                      const rect = e.currentTarget.getBoundingClientRect()
                                      openContext(a, e.currentTarget, rect.left, rect.bottom)
                                      return
                                    }
                                    if (e.key === " " && !a.protected) {
                                      e.preventDefault()
                                      if (!e.repeat) checkApp(a.id, e.shiftKey)
                                    }
                                    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return
                                    e.preventDefault()
                                    const row = e.currentTarget.closest(".entry")
                                    const sibling =
                                      e.key === "ArrowDown"
                                        ? row?.nextElementSibling
                                        : row?.previousElementSibling
                                    const node =
                                      sibling?.querySelector<HTMLButtonElement>(".entryHit")
                                    node?.focus()
                                    if (active) node?.click()
                                  }}
                                >
                                  {a.name}
                                </button>
                                {(active || pref.layout === "grid") && (
                                  <small className="ellipsis">
                                    {a.publisher &&
                                    a.publisher.toLowerCase() !== a.name.toLowerCase()
                                      ? a.publisher
                                      : a.version ||
                                        (pref.layout === "grid" &&
                                        (!a.bytes || a.kind === "Store")
                                          ? ""
                                          : a.kind)}
                                  </small>
                                )}
                              </div>
                            </div>
                          ) : (
                            <span
                              key={k}
                              title={String(a[k] || "")}
                              className={"ellipsis " + k}
                            >
                              {k === "bytes"
                                ? formatSize(a.bytes)
                                : k === "when"
                                  ? displayDate(a.when)
                                  : a[k] || "—"}
                            </span>
                          ),
                        )}
                        {pref.layout === "grid" ? (
                          <small className="tileInfo">
                            {a.kind === "Store"
                              ? "Microsoft Store"
                              : a.bytes
                                ? formatSize(a.bytes)
                                : a.kind}
                          </small>
                        ) : (
                          <ChevronRight className="next" />
                        )}
                      </div>
                    ))
                  )}
                </div>
                <div className="row status">
                  {chosen.length ? (
                    <>
                      <button
                        className="link"
                        onClick={() => {
                          anchor.current = ""
                          setBatch([])
                        }}
                      >
                        {locale.number(chosen.length)}{" "}
                        {t(chosen.length > 1 ? "sélectionnées" : "sélectionnée", "selected")}{" "}
                        <X />
                      </button>
                      {chosen.length === 1 && (
                        <span className="ellipsis batchName" title={chosen[0].name}>{chosen[0].name}</span>
                      )}
                      <i />
                      <Btn
                        style="danger"
                        label={t("Désinstaller", "Uninstall")}
                        icon={Trash2}
                        action={() => ask(chosen)}
                      />
                    </>
                  ) : (
                    <span>
                      {locale.number(shown.length)}{" "}
                      {t(
                        shown.length === 1 ? "application" : "applications",
                        shown.length === 1 ? "app" : "apps",
                      )}
                    </span>
                  )}
                </div>
              </div>
              {active && (
                <Inspector
                  key={active.id}
                  item={active}
                  selecting={chosen.length > 0}
                  close={() => select("")}
                  remove={() => ask([active])}
                  help={() => chooseScan({ name: active.name, preview: active })}
                  openSettings={() => tool("settings")}
                  analyze={(m) => analyze(active, m)}
                  mode={pref.mode}
                  copy={copy}
                  notify={notify}
                />
              )}
            </section>
          </>
        )}
        {page === 1 && (
          <>
            <div className="filters row">
              <SearchBox
                term={filter}
                set={setFilter}
                hint={t("Rechercher au démarrage", "Search startup items")}
              />
              <i />
              <Btn
                label={t("Paramètres Windows", "Windows settings")}
                icon={ExternalLink}
                action={() => tool("startup")}
              />
            </div>
            <div className="generic scroll">
              {starts
                .filter((a) => normalize(a.name + " " + a.command).includes(normalize(filter)))
                .map((a) => (
                  <div className="item" key={a.id}>
                    <Power />
                    <div className="flex">
                      <b className="ellipsis" title={a.name}>
                        {a.name}
                      </b>
                      <small className="ellipsis" title={a.command}>
                        {a.command}
                      </small>
                    </div>
                    <span className="muted">{localize(a.scope)}</span>
                    {(a.parked || a.blocked) && (
                      <span className="note">
                        {a.parked
                          ? t("Suspendu", "Paused")
                          : t("Désactivé dans Windows", "Disabled in Windows")}
                      </span>
                    )}
                    {a.command && (
                      <Btn
                        title={t("Copier la commande", "Copy command")}
                        icon={Copy}
                        style="flat tiny"
                        action={() => copy(a.command)}
                      />
                    )}
                    {a.writable ? (
                      <Switch
                        label={t("Démarrage de ", "Run at startup · ") + a.name}
                        enabled={!a.parked}
                        set={() =>
                          work(t("Démarrage", "Startup"), async () => {
                            await invoke("startup_toggle", { id: a.id, command: a.command })
                            aux(1)
                          })
                        }
                      />
                    ) : (
                      <Btn
                        title={t("Gérer dans Windows", "Manage in Windows")}
                        icon={ArrowUpRight}
                        action={() => tool("startup")}
                      />
                    )}
                  </div>
                ))}
              {shortcuts
                .filter((a) => normalize(a.name + " " + a.path).includes(normalize(filter)))
                .map((a) => (
                  <div className="item" key={a.path}>
                    <FileSymlink />
                    <div className="flex">
                      <b className="ellipsis">{a.name}</b>
                      <small className="ellipsis" title={a.path}>
                        {a.path}
                      </small>
                    </div>
                    <span className="muted">{localize(a.scope)}</span>
                    <span className="note">{t("Raccourci", "Shortcut")}</span>
                    <Btn
                      title={t("Copier le chemin", "Copy path")}
                      icon={Copy}
                      action={() => copy(a.path)}
                    />
                  </div>
                ))}
              {!shortcuts.some((a) =>
                normalize(a.name + " " + a.path).includes(normalize(filter)),
              ) &&
                !starts.some((a) =>
                  normalize(a.name + " " + a.command).includes(normalize(filter)),
                ) && (
                  <Empty icon={Power}>
                    {t("Aucune entrée correspondante", "No matching entries")}
                  </Empty>
                )}
            </div>
          </>
        )}
        {page === watchPage && (
          <InstallWatch
            state={watch}
            run={watchAction}
            retry={loadWatch}
            copy={copy}
            exportMenu={(ids) => reportMenu("watch", ids)}
          />
        )}
        {page === 2 && !scan && (
          <Cleaner
            scan={clean}
            catalog={catalog}
            ready={!loading && !storeLoading && !storeError && inventories.current.has(false)}
            pending={pending}
            review={chooseScan}
            files={filesTab}
            notify={notify}
            level={pref.mode}
          />
        )}
        {directItems && (simpleResults || scan?.error) && currentScan && scan && (
          <DirectResults
            key={scan.revision}
            report={scan}
            restore={() => {
              setScan(null)
              go(3)
            }}
            groups={directItems}
            deep={currentScan.mode === "deep"}
            ignored={pref.ignored}
            marks={marks}
            mark={markFiles}
            move={(items) => change(false, items)}
            retry={() => loadScan(currentScan)}
            advanced={suggestAdvanced ? () => loadScan({ ...currentScan, mode: "deep" }) : undefined}
            finish={closeScan}
          />
        )}
        {currentScan && !currentScan.direct && scan?.error && (
          <Empty icon={TriangleAlert}>{localize(scan.error)}</Empty>
        )}
        {((currentScan && !simpleResults && !scan?.error) || page === 3) && (
          <Findings
            key={page + "-" + scan?.revision}
            appScan={
              !!currentScan &&
              !currentScan.fields.preview &&
              !!(currentScan.app || currentScan.fields.query)
            }
            preview={currentScan?.fields.preview}
            denied={page === 3 ? [] : scan?.denied}
            nameOnly={!!currentScan?.fields.query && !currentScan.fields.target && !currentScan.fields.id}
            deepScan={
              currentScan &&
              currentScan.mode === "standard" &&
              !scan?.quarantined && !scan?.recycled &&
              (currentScan.app || currentScan.fields.query)
                ? () => loadScan({ ...currentScan, mode: "deep" })
                : undefined
            }
            manage={() => show("exclusions")}
            exportMenu={(ids) => reportMenu(page === 3 ? "vault" : "results", ids)}
            saved={page === 3}
            incomplete={page === 3 ? [] : scan?.incomplete}
            items={page === 3 ? vault : scan?.hits || []}
            ignored={pref.ignored}
            exclude={(v) => settings({ ignored: v })}
            marks={marks}
            mark={markFiles}
            copy={copy}
            change={change}
            notify={notify}
          />
        )}
        {page === 4 && (
          <div className="generic scroll">
            {logs.length ? (
              logs.map((l, i) => (
                <div className="item" key={i}>
                  <History />
                  <div className="flex">
                    <b className="ellipsis">{l.name}</b>
                    <small>{localize(l.action)}</small>
                  </div>
                  <span className="muted">{displayDate(l.date)}</span>
                </div>
              ))
            ) : (
              <Empty icon={History}>
                {t("Aucune opération enregistrée", "No activity yet")}
              </Empty>
            )}
          </div>
        )}
        {page === 5 && (
          <div className="generic scroll">
            <div className="toolSearch">
              <SearchBox
                term={filter}
                set={setFilter}
                hint={t("Rechercher un outil", "Search tools")}
              />
            </div>
            <div className="tools plumeTools">
              {toolPages
                .filter(([, name]) => normalize(name).includes(normalize(filter)))
                .map(([id, name, Icon]) => (
                  <button key={id} onClick={() => browse(id, true)}>
                    <Icon />
                    {name}
                    <i />
                    <ChevronRight />
                  </button>
                ))}
            </div>
            {systemTools.some(([, name]) => normalize(name).includes(normalize(filter))) && (
              <h3 className="windowsGroup">Windows</h3>
            )}
            <div className="tools">
              {systemTools
                .filter(([, n]) => normalize(n).includes(normalize(filter)))
                .map(([id, n, I]) => (
                  <button
                    key={id}
                    onClick={() => (id === "checkpoint" ? checkpoint() : tool(id))}
                  >
                    <I />
                    {n}
                    <i />
                    <ArrowUpRight />
                  </button>
                ))}
            </div>
          </div>
        )}
        {page === 6 && (
          <div className="generic scroll settings">
            <div className="item">
              <b id="language-label">{t("Langue", "Language")}</b>
              <i />
              <div className="seg" role="group" aria-labelledby="language-label">
                {(["fr", "en"] as const).map((language) => (
                  <button
                    key={language}
                    lang={language}
                    aria-pressed={pref.language === language}
                    className={pref.language === language ? "on" : ""}
                    disabled={switching}
                    onClick={() => void switchLanguage(language)}
                  >
                    {language === "fr" ? "Français" : "English"}
                  </button>
                ))}
              </div>
            </div>
            <div className="item">
              <b>{t("Apparence", "Appearance")}</b>
              <i />
              <div className="seg">
                {(["auto", "light", "dark"] as const).map((theme, i) => (
                  <button
                    key={theme}
                    aria-pressed={pref.theme === theme}
                    className={pref.theme === theme ? "on" : ""}
                    onClick={() => settings({ theme })}
                  >
                    {[t("Système", "System"), t("Clair", "Light"), t("Sombre", "Dark")][i]}
                  </button>
                ))}
              </div>
            </div>
            <div className="item">
              <b>{t("Vue compacte", "Compact view")}</b>
              <i />
              <Switch
                label={t("Vue compacte", "Compact view")}
                enabled={pref.dense}
                set={() => settings({ dense: !pref.dense })}
              />
            </div>
            <div className="item">
              <b>
                {t(
                  "Point de restauration avant désinstallation",
                  "Create a restore point before uninstalling",
                )}
              </b>
              <i />
              <Switch
                label={t(
                  "Point de restauration avant désinstallation",
                  "Create a restore point before uninstalling",
                )}
                enabled={pref.checkpoint}
                set={() => settings({ checkpoint: !pref.checkpoint })}
              />
            </div>
            <div className="item">
              <b>{t("Recherches manuelles", "Manual scans")}</b>
              <i />
              <div className="seg">
                {(["standard", "deep"] as const).map((m) => (
                  <button
                    key={m}
                    aria-pressed={pref.mode === m}
                    className={pref.mode === m ? "on" : ""}
                    onClick={() => settings({ mode: m })}
                  >
                    {m === "standard" ? "Normal" : t("Avancé", "Advanced")}
                  </button>
                ))}
              </div>
            </div>
            <div className="item">
              <b>Exclusions{pref.ignored.length > 0 && ` (${pref.ignored.length})`}</b>
              <i />
              <Btn label={t("Gérer", "Manage")} action={() => show("exclusions")} />
            </div>
            <div className="item">
              <b>{t("Données locales", "Local data")}</b>
              <i />
              <Btn
                icon={FolderOpen}
                label={t("Ouvrir le dossier", "Open folder")}
                action={() => tool("data")}
              />
            </div>
            <button
              type="button"
              className="item info updateSetting"
              aria-label={updateLabel}
              onClick={() => show("updates")}
            >
              <RefreshCw />
              {updateLabel}
              <i />
              {updates.offer && <span>Plume {updates.offer.version}</span>}
              <ChevronRight />
            </button>
            <button type="button" className="item info" onClick={() => show("tutorial")}>
              <CirclePlay />
              {tutorialLabel}
              <i />
              <ChevronRight />
            </button>
            <button type="button" className="item info" onClick={() => show("about")}>
              <img src={mark} width="21" alt="" />
              {t("À propos", "About")}
              <i />
              <ChevronRight />
            </button>
          </div>
        )}
      </main>
      {context && (
        <div
          ref={contextMenu}
          className="menu contextMenu"
          style={{ left: context.x, top: context.y }}
          role="menu"
          aria-label={context.app.name}
          onKeyDown={(e) => {
            if (e.key === "Tab") {
              setContext(null)
              contextOrigin.current?.focus({ preventScroll: true })
              return
            }
            if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return
            e.preventDefault()
            const items = Array.from(e.currentTarget.querySelectorAll("button"))
            const delta = e.key === "ArrowUp" ? -1 : 1
            const next =
              (items.indexOf(e.target as HTMLButtonElement) + delta + items.length) %
              items.length
            items[e.key === "Home" ? 0 : e.key === "End" ? items.length - 1 : next].focus()
          }}
        >
          <button role="menuitem" onClick={() => select(context.app.id)}>
            <AppWindow />
            {t("Afficher les détails", "Show details")}
          </button>
          {context.app.location && (
            <button
              role="menuitem"
              onClick={() =>
                invoke("open_app", { id: context.app.id }).catch((e) => notify(String(e)))
              }
            >
              <FolderOpen />
              {t("Ouvrir le dossier", "Open folder")}
            </button>
          )}
          <button
            role="menuitem"
            onClick={() => copy(context.app.name + " " + context.app.version)}
          >
            <Copy />
            {t("Copier le nom et la version", "Copy name and version")}
          </button>
          {context.app.key && (
            <button
              role="menuitem"
              onClick={() =>
                work(t("Sauvegarde", "Backing up"), async () =>
                  notify(await invoke<string>("export_application", { id: context.app.id })),
                )
              }
            >
              <Download />
              {t("Exporter la clé .reg", "Export registry key (.reg)")}
            </button>
          )}
          <hr />
          <button role="menuitem" onClick={() => analyze(context.app, "deep")}>
            <FolderSearch />
            {t("Scanner en mode avancé", "Run advanced scan")}
          </button>
          {!chosen.length && !context.app.protected && (
            <button role="menuitem" onClick={() => ask([context.app], true)}>
              <ShieldCheck />
              {t("Options de désinstallation", "Uninstall options")}
            </button>
          )}
          {!chosen.length && !context.app.protected && (
            <button role="menuitem" onClick={() => ask([context.app])}>
              <Trash2 />
              {t("Désinstaller…", "Uninstall…")}
            </button>
          )}
        </div>
      )}
      {modal === "tutorial" && <Tutorial close={() => show("")} />}
      {modal === "battleNet" && guided && (
        <BattleNetGuide
          game={guided.game}
          launcher={catalog.filter((a) => a.blizzard === "launcher" && !a.protected).length === 1}
          checkpoint={
            withPoint && !guided.failed
              ? async () => {
                  await invoke("checkpoint")
                  setPoint(false)
                }
              : undefined
          }
          windows={guided.failed ? undefined : () => remove([guided.game], withPoint)}
          refresh={async () => {
            await refreshKind(false)
            return inventories.current.get(false)
          }}
          scan={() => chooseScan({ name: guided.game.name, external: "game" })}
          preview={() => {
            chooseScan({ name: guided.game.name, preview: guided.game, external: "game" })
            setStillListed(true)
          }}
          close={() => show("")}
        />
      )}
      {modal === "postScan" && scanChoice && (
        <ScanChoice
          key={scanChoice.completed ? "completed" : "review"}
          target={scanChoice}
          start={startScan}
          recheck={recheckUninstall}
          checking={probing}
          stillListed={stillListed || !!(scanChoice.preview && scanChoice.failure)}
          assistance={externalApp && (!scanChoice.pending || stillListed) && (
            <VendorNotice
              note={uninstallNotes([externalApp], catalog)[0]}
              app={externalApp}
              catalog={catalog}
              showApps={showRelated}
              blocked
            />
          )}
          backToGuide={
            scanChoice.external && scanChoice.preview && scanChoice.preview === guided?.game
              ? () => show("battleNet")
              : undefined
          }
          close={() => show("")}
          error={resultError || scanChoice.failure || ""}
        />
      )}
      {modal === "updates" && (
        <Updates
          updates={updates}
          auto={pref.checkUpdates}
          setAuto={(checkUpdates) => settings({ checkUpdates })}
          tracking={!!watch?.active}
          close={() => show("")}
        />
      )}
      {modal === "about" && (
        <Dialog title={t("À propos", "About")} close={() => show("")}>
          <div className="row aboutPlume">
            <img src={mark} width="44" alt="" />
            <div>
              <b>Plume {version}</b>
              <small>Windows x64 · MIT</small>
            </div>
          </div>
        </Dialog>
      )}
      {modal === "uninstall" && (
        <Dialog
          title={
            queue.length === 1
              ? t("Désinstaller cette application ?", "Uninstall this app?")
              : t("Désinstaller ces applications ?", "Uninstall these apps?")
          }
          close={() => show("")}
        >
          <div
            className="dialogList"
            tabIndex={0}
            role="group"
            aria-label={t("Applications sélectionnées", "Selected apps")}
          >
            {queue.map((a) => (
              <div key={a.id} className="item">
                <Logo item={a} />
                <div className="flex">
                  <b className="ellipsis">{a.name}</b>
                  <small className="ellipsis">
                    {[a.publisher, a.version || a.kind].filter(Boolean).join(" · ")}
                  </small>
                </div>
              </div>
            ))}
          </div>
          {!singleGame && (
            <BattleNetNote
              games={games}
              launcherOnly={queue.some((a) => a.blizzard === "launcher") && !queue.some(isWow)}
              guide={guideGame}
            />
          )}
          {notes.length > 0 && (
            <div className={notes.length > 3 ? "manyGuides" : undefined}>
              {notes.map((note) => (
                <VendorNotice
                  key={note.id}
                  note={note}
                  app={queue.length === 1 ? queue[0] : undefined}
                  catalog={catalog}
                  showApps={showRelated}
                />
              ))}
            </div>
          )}
          <p>
            {queue.length > 1 &&
              t(
                "Confirmez chaque désinstallation séparément. ",
                "Confirm each uninstall separately. ",
              )}
            {t(
              "Plume ne pourra pas restaurer les données effacées par le désinstalleur.",
              "Plume cannot restore data deleted by the uninstaller.",
            )}
          </p>
          <label className="row pointRow">
            <CheckBox
              checked={withPoint}
              set={() => setPoint(!withPoint)}
              label={t("Créer un point de restauration", "Create a restore point")}
            />
            {t("Créer un point de restauration", "Create a restore point")}
          </label>
          <button className="link" onClick={() => tool("restore")}>
            <ShieldCheck />
            {t("Protection du système", "System Protection")}
            <ArrowUpRight />
          </button>
          <div className="row footer">
            <i />
            <Btn label={t("Annuler", "Cancel")} action={() => show("")} />
            <Btn
              label={
                launcherOnly
                  ? t("Retirer Battle.net seul", "Remove Battle.net only")
                  : singleGame
                    ? t("Continuer avec Battle.net", "Continue with Battle.net")
                    : eaOnly
                      ? t("Désinstaller EA app", "Uninstall the EA app")
                      : t("Continuer", "Continue")
              }
              style={singleGame ? "primary" : "danger"}
              action={() => (singleGame ? guideGame(queue[0]) : remove(queue, withPoint))}
            />
          </div>
        </Dialog>
      )}
      {(modal === "result" || modal === "errors" || modal === "blocked") && (
        <Dialog
          title={
            modal === "blocked"
              ? t("Point de restauration indisponible", "Restore point unavailable")
              : modal === "errors"
                ? t("Éléments non déplacés", "Items that couldn’t be moved")
                : t("Résultat", "Results")
          }
          close={() => show("")}
        >
          <div
            className="dialogList"
            tabIndex={0}
            role="group"
            aria-label={t("Détails", "Details")}
          >
            {(modal === "errors" ? fileErrors : status).map((s, i) => (
              <p key={i}>{s}</p>
            ))}
            {modal === "result" && resultError && <p role="alert">{resultError}</p>}
            {modal === "result" && pending?.preview && status.length > 1 && (
              <button className="link" onClick={() => chooseScan(pending)}>
                <RefreshCw />
                {t("Vérifier le retrait", "Check removal")} · {pending.name}
              </button>
            )}
            {modal === "result" && queue.length > 0 && (
              <div className="row batchLevel">
                <b>{t("Recherche de résidus", "Leftover scan")}</b>
                <i />
                <select
                  aria-label={t("Mode de recherche", "Scan mode")}
                  value={batchMode}
                  onChange={(e) =>
                    setBatchMode(e.target.value === "deep" ? "deep" : "standard")
                  }
                >
                  <option value="standard">Normal</option>
                  <option value="deep">{t("Avancé", "Advanced")}</option>
                </select>
              </div>
            )}
            {modal === "result" &&
              queue.map((a) => (
                <button
                  className="link"
                  key={a.id}
                  onClick={() => {
                    show("")
                    analyze(a, batchMode, true, true)
                  }}
                >
                  <FolderSearch />
                  {t("Résidus ·", "Leftovers ·")} {a.name}
                </button>
              ))}
          </div>
          <div className="row footer">
            <i />
            <Btn label={t("Fermer", "Close")} action={() => show("")} />
          </div>
        </Dialog>
      )}
      {modal === "exclusions" && (
        <Dialog title="Exclusions" close={() => show("")}>
          <form
            className="row ruleForm"
            onSubmit={(e) => {
              e.preventDefault()
              if (!nextPath || pref.ignored.includes(nextPath)) return
              settings({ ignored: [...pref.ignored, nextPath] })
              setExclusionInput("")
            }}
          >
            <input
              placeholder={t("Chemin complet ou clé de registre", "Full path or registry key")}
              aria-label={t("Chemin à exclure", "Path to exclude")}
              value={exclusionInput}
              onChange={(e) => setExclusionInput(e.target.value)}
            />
            <button
              type="submit"
              className="btn primary"
              disabled={!nextPath || pref.ignored.includes(nextPath)}
            >
              {t("Ajouter", "Add")}
            </button>
          </form>
          <div className="dialogList">
            {pref.ignored.map((path) => (
              <div className="item" key={path}>
                <span className="flex break">{path}</span>
                <Btn
                  title={t("Retirer l’exclusion", "Remove exclusion")}
                  icon={X}
                  action={() => settings({ ignored: toggle(pref.ignored, path) })}
                />
              </div>
            ))}
          </div>
        </Dialog>
      )}
      {countdown > 0 && (
        <div className="overlay">
          <div className="progress">
            <Crosshair />
            {t("Passez à la fenêtre à identifier ·", "Switch to the window to identify ·")}{" "}
            {countdown} s
            <Btn
              label={t("Annuler", "Cancel")}
              action={() => {
                cancelTarget.current = true
                setCount(0)
              }}
            />
          </div>
        </div>
      )}
      {busy && (
        <div className="overlay">
          <div className="progress">
            {interrupt !== "cancel_scan" && <LoaderCircle className="spin" />}
            <span role="status">{busy}</span>
            {interrupt === "cancel_scan" && <progress aria-label={busy} />}
            {canStop && (
              <Btn
                label={t("Arrêter après celle-ci", "Stop after this app")}
                action={() => {
                  stopAfterCurrent.current = true
                  setCanStop(false)
                  notify(
                    t(
                      "Le lot s’arrêtera après cette application.",
                      "The batch will stop after this app.",
                    ),
                  )
                }}
              />
            )}
            {interrupt && <Btn label={t("Annuler", "Cancel")} action={cancelMeasurement} />}
          </div>
        </div>
      )}
      {toast && (
        <div role="status" className="toast" onClick={() => notify("")}>
          {toast}
          <X />
        </div>
      )}
    </div>
  )
}
async function start() {
  const initial = readPrefs()
  // Set the native prompt language before the first interactive render.
  const [diagnostic] = await Promise.all([
    invoke<boolean>("diagnostic_mode"),
    invoke("set_language", { language: initial.language }),
  ])
  document.documentElement.lang = initial.language
  createRoot(document.getElementById("root")!).render(
    <App initial={initial} diagnostic={diagnostic} />,
  )
}
void start().catch(() => {
  const language = readPrefs().language
  document.documentElement.lang = language
  const root = document.getElementById("root")!
  root.setAttribute("role", "alert")
  root.style.cssText = "color:white;margin:3rem;font:16px system-ui"
  root.textContent = locales[language].t(
    "Impossible de démarrer Plume. Relancez l’application.",
    "Plume couldn’t start. Reopen the app to try again.",
  )
})
