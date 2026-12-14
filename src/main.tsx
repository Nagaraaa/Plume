import React, { useEffect, useRef, useState, useMemo, ReactNode } from "react"
import { createRoot } from "react-dom/client"
import { invoke } from "@tauri-apps/api/core"
import { getCurrentWindow } from "@tauri-apps/api/window"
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
  displayDate,
  formatSize,
  labels,
  manualReview,
  refine,
  sameInstallation,
  scanMatchesInventory,
  uninstallNotes,
  selectRange,
  statusLabels,
  normalize,
} from "./model"
import { Btn, Empty, CheckBox, Switch, toggle, Logo, Dialog, SearchBox } from "./components"
import mark from "./mark.svg"
import "./style.css"
import "./polish.css"
import { Inspector } from "./Inspector"
import { Cleaner } from "./Cleaner"
import { Findings } from "./Findings"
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

const nav = [
  ["Applications", LayoutGrid],
  ["Démarrage", Power],
  ["Nettoyage", BrushCleaning],
  ["Quarantaine", ArchiveRestore],
  ["Historique", History],
  ["Outils Windows", Wrench],
  ["Réglages", Settings2],
  ["Suivi d’installation", ScanLine],
] as const
const watchPage = 7
const watchLabels = {
  start: "Relevé initial",
  finish: "Comparaison en cours",
  verify: "Vérification des ajouts",
  cancel: "Arrêt du suivi",
}
const win = getCurrentWindow()
type ScanRequest = {
  title: string
  mode: Mode
  removed?: boolean
  allowManual?: boolean
  app?: AppInfo
  fields: {
    id?: string
    receipt?: string
    query?: string | null
    target?: string
    source?: Source | null
    days?: number
    types?: string[] | null
  }
}
type ScanReport = { hits: Finding[]; incomplete: string[] }
type ScanResult = {
  request: ScanRequest
  hits: Finding[]
  incomplete?: string[]
  revision: number
  error?: string
}
type QueueItem = AppInfo & { receipt?: string }

function readPrefs(): Prefs {
  try {
    return preferenceData(localStorage.getItem("prefs"))
  } catch {
    return defaults
  }
}
const systemTools: [string, string, LucideIcon][] = [
  ["settings", "Applications installées", AppWindow],
  ["programs", "Programmes et fonctionnalités", Boxes],
  ["components", "Fonctionnalités Windows", Package],
  ["startup", "Applications au démarrage", Power],
  ["manager", "Gestionnaire des tâches", Activity],
  ["services", "Services", Settings2],
  ["restore", "Protection du système", ShieldCheck],
  ["storage", "Stockage", HardDrive],
  ["disk", "Nettoyage de disque", BrushCleaning],
  ["drivers", "Gestionnaire de périphériques", Cpu],
  ["event", "Observateur d’événements", ClipboardList],
  ["monitor", "Moniteur de ressources", Monitor],
  ["info", "Informations système", Monitor],
  ["partitions", "Gestion des disques", HardDrive],
  ["optimize", "Optimiser les lecteurs", HardDriveDownload],
  ["scheduler", "Planificateur de tâches", Clock3],
  ["resources", "Analyseur de performances", ChartNoAxesCombined],
  ["stability", "Moniteur de fiabilité", HeartPulse],
  ["recovery", "Restauration du système", ArchiveRestore],
  ["updates", "Historique des mises à jour", FileClock],
  ["defaultapps", "Applications par défaut", Grid2X2],
  ["fileoptions", "Options de l’Explorateur", FolderCog],
]
function App() {
  const [page, setPage] = useState(0),
    [pref, setPref] = useState(readPrefs),
    [systemDark, setSystemDark] = useState(matchMedia("(prefers-color-scheme: dark)").matches)
  const dark = pref.theme === "dark" || (pref.theme === "auto" && systemDark)
  const settings = (change: Partial<Prefs>) => setPref((p) => ({ ...p, ...change }))
  const [catalog, setCatalog] = useState<AppInfo[]>([]),
    [loading, setLoading] = useState(true),
    [storeLoading, setStoreLoading] = useState(true),
    [storeError, setStoreError] = useState(false)
  const [watch, setWatch] = useState<WatchState | null>(null)
  const [logos, setLogos] = useState<Record<string, string>>({}),
    [term, search] = useState(""),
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
    [modal, show] = useState(""),
    [busy, setBusy] = useState(""),
    [toast, notify] = useState(""),
    [countdown, setCount] = useState(0)
  const interrupt =
    busy === "Analyse en cours"
      ? "cancel_scan"
      : [watchLabels.start, watchLabels.finish, watchLabels.verify].includes(busy)
        ? "watch_cancel"
        : null
  const cancelMeasurement = () => {
    if (interrupt) void invoke(interrupt).catch((e) => notify(String(e)))
  }
  const stopAfterCurrent = useRef(false)
  const [canStop, setCanStop] = useState(false)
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
  const currentScan = page === 2 ? scan?.request : undefined
  const notes = modal === "uninstall" ? uninstallNotes(queue, catalog) : []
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
      ),
    [catalog, match, term, group, sort, reverse, statusFilter, field],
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
      y: Math.min(Math.max(8, y), innerHeight - 275),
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
      .then(() => notify("Copié"))
      .catch(() => notify("Copie indisponible"))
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
        const ids = refine(data, "", 0, "name", false)
          .filter((a) => a.icon || a.location)
          .map((a) => a.id)
        void (async () => {
          while (ids.length && inventories.current.get(store) === data) {
            const images = await invoke<Record<string, string>>("icons", {
              ids: ids.splice(0, 20),
            }).catch(() => ({}))
            if (inventories.current.get(store) === data)
              setLogos((old) => ({ ...old, ...images }))
          }
        })()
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
        setCatalog(Array.from(inventories.current.values()).flat())
        refreshing.current.delete(store)
        setReading(false)
      })
    refreshing.current.set(store, update)
    return update
  }
  function refresh() {
    pop("")
    setContext(null)
    setLogos({})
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
          throw "Rapport indisponible."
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
    void loadWatch()
    const mq = matchMedia("(prefers-color-scheme: dark)")
    mq.onchange = () => setSystemDark(mq.matches)
    return () => {
      mq.onchange = null
    }
  }, [])
  useEffect(() => {
    try {
      localStorage.setItem("prefs", JSON.stringify(pref))
    } catch {
      notify("Réglages non enregistrés.")
    }
  }, [pref])
  useEffect(() => {
    if (loading || storeLoading) return
    void invoke<boolean>("diagnostic_mode")
      .then(async (diagnostic) => {
        if (!diagnostic) return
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
            complete &&
            results.slice(0, 2).every(Array.isArray) &&
            Array.isArray(results[2].hits)
        } catch {
          complete = false
        }
        await invoke("rendered", { rows: document.querySelectorAll(".entry").length, complete })
      })
      .catch(() => {})
  }, [loading, storeLoading, storeError])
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
        if (popup) pop("")
        else if (selected) select("")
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
    await work("Identification", async () => {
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
    if (
      currentScan?.removed &&
      status.length > 1 &&
      queue.some((a) => a.receipt === currentScan.fields.receipt)
    ) {
      go(0)
      show("result")
    }
  }
  function loadScan(request: ScanRequest) {
    markFiles([])
    setResultError("")
    return work(
      "Analyse en cours",
      async () => {
        if (request.removed && !request.fields.receipt)
          throw "Retrait non vérifié. Analyse indisponible."
        if (request.app) {
          const store = request.app.kind === "Store"
          if (request.removed && modal === "result" && !inventories.current.has(store))
            await refreshKind(store)
          else await refreshing.current.get(store)
          const current = inventories.current.get(store)
          if (!current) throw "Inventaire indisponible. Actualisez la liste."
          if (!scanMatchesInventory(request.app, current, !!request.removed))
            throw "L’installation a changé. Vérifiez la liste des applications."
        }
        const { hits, incomplete } = await invoke<ScanReport>("scan", {
          id: null,
          query: null,
          source: null,
          days: 7,
          types: null,
          ...request.fields,
          mode: request.mode,
        })
        setScan((previous) => ({
          request,
          hits,
          incomplete,
          revision: (previous?.revision ?? 0) + 1,
        }))
        go(2)
      },
      (message) => {
        if (currentScan) {
          // Never leave stale movable results behind after an unsuccessful rescan.
          setScan((previous) => ({
            request,
            hits: [],
            revision: (previous?.revision ?? 0) + 1,
            error: message,
          }))
          return
        }
        setScan(null)
        if (request.removed) {
          setResultError(request.title + " — " + message)
          show("result")
        } else notify(message)
      },
    )
  }
  function analyze(a: QueueItem, mode: Mode = pref.mode, removed = false) {
    return loadScan({
      title: a.name,
      app: a,
      mode,
      removed,
      allowManual: manualReview(a),
      fields: removed ? { id: a.id, receipt: a.receipt } : { id: a.id },
    })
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
    return work("Création du point de restauration", async () => {
      await invoke("checkpoint")
      notify("Point de restauration vérifié.")
    })
  }
  function ask(items: AppInfo[]) {
    if (!items.length) return
    if (items.some((a) => refreshing.current.has(a.kind === "Store"))) {
      notify("Actualisation en cours.")
      return
    }
    setPoint(pref.checkpoint)
    setResultError("")
    setQueue(items)
    setStatus([])
    show("uninstall")
  }
  async function remove() {
    const items = queue
    stopAfterCurrent.current = false
    show("")
    if (withPoint) {
      setBusy("Création du point de restauration")
      try {
        await invoke("checkpoint")
      } catch (e) {
        setBusy("")
        setStatus([String(e), "Aucune désinstallation lancée."])
        show("blocked")
        return
      }
    }
    const removed: QueueItem[] = []
    const attempted = new Set<boolean>()
    const report: string[] = []
    let interrupted = false
    for (const [index, a] of items.entries()) {
      setBusy(index + 1 + " / " + items.length + " · " + a.name)
      setCanStop(index + 1 < items.length)
      try {
        const store = a.kind === "Store"
        const current = inventories.current.get(store)
        if (
          refreshing.current.has(store) ||
          !current ||
          !scanMatchesInventory(a, current, false)
        )
          throw "L’installation a changé. Vérifiez la liste des applications."
        attempted.add(store)
        const { gone, restart, receipt } = await invoke<{
          gone: boolean
          restart: boolean
          receipt?: string
        }>("uninstall", {
          id: a.id,
        })
        const message = gone
          ? "Entrée retirée de Windows."
          : "Toujours répertoriée dans Windows."
        report.push(a.name + " — " + message + (restart ? " Redémarrage demandé." : ""))
        if (gone && !restart) {
          if (receipt?.trim()) removed.push({ ...a, receipt })
          else
            report.push(
              a.name + " — Analyse indisponible. Référence de désinstallation manquante.",
            )
        }
        interrupted = restart || !gone || stopAfterCurrent.current
      } catch (e) {
        report.push(a.name + " — " + String(e))
        interrupted = true
      }
      if (interrupted) {
        const left = items.length - index - 1
        if (left > 0)
          report.push(
            left === 1
              ? "Une désinstallation non lancée."
              : left + " désinstallations non lancées.",
          )
        break
      }
    }
    setCanStop(false)
    setBusy("Actualisation")
    await Promise.all(Array.from(attempted, refreshKind))
    setBatch([])
    select("")
    setStatus(report)
    setBusy("")
    setQueue(removed)
    if (!interrupted && pref.after && removed.length === 1 && items.length === 1) {
      setMatch(null)
      await analyze(removed[0], pref.mode, true)
    } else show("result")
  }
  function change(restore: boolean, marked: Finding[], recycle = false) {
    work(recycle ? "Corbeille" : restore ? "Restauration" : "Mise en quarantaine", async () => {
      const result = await invoke<{ done: string[]; errors: string[] }>("change_files", {
        ids: marked.map((a) => a.id),
        restore,
        recycle,
      })
      if (marked.some((a) => a.category === "Registre") && result.done.length) refresh()
      if (restore) aux(3)
      else
        setScan(
          (old) => old && { ...old, hits: old.hits.filter((x) => !result.done.includes(x.id)) },
        )
      markFiles([])
      if (result.done.length)
        notify(
          result.done.length +
            " " +
            (result.done.length === 1 ? "élément" : "éléments") +
            " · " +
            (recycle ? "Corbeille" : restore ? "Restauration terminée" : "En quarantaine"),
        )
      if (result.errors.length) {
        setFileErrors(result.errors)
        show("errors")
      }
    })
  }
  function menu(id: string, trigger: ReactNode, children: ReactNode) {
    return (
      <div className="menuWrap" onClick={(e) => e.stopPropagation()}>
        <div onClick={() => pop(popup === id ? "" : id)}>{trigger}</div>
        {popup === id && <div className="menu">{children}</div>}
      </div>
    )
  }
  function reportMenu(source: "catalog" | "results" | "vault" | "watch", ids: string[]) {
    if (!ids.length) return null
    const columns = (Object.keys(labels) as Column[]).filter((k) => pref.columns[k])
    return menu(
      "report",
      <Btn title="Exporter la liste" icon={Download} action={() => {}} />,
      <>
        {["csv", "html", "txt"].map((format, i) => (
          <button
            key={format}
            onClick={() =>
              work("Export", async () => {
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
            {["Tableur (.csv)", "Page web (.html)", "Texte (.txt)"][i]}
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
  const available = shown.filter((a) => !a.protected)
  const chosen = available.filter((a) => batch.includes(a.id))
  const chooseAll = available.length > 0 && chosen.length === available.length
  const pageTitle = currentScan?.title ?? nav[page][0]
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
      <aside inert={!!busy || countdown > 0}>
        <div className="brand" data-tauri-drag-region>
          <img alt="" src={mark} />
          Plume
        </div>
        <nav>
          {[0, watchPage, 1, 2, 3, 4, 5].map((i) => {
            const [name, Icon] = nav[i]
            return (
              <React.Fragment key={name}>
                {i === 3 && <hr />}
                <button className={page === i ? "current" : ""} onClick={() => go(i)}>
                  <Icon />
                  {i === watchPage ? "Suivi" : name}
                  {i === watchPage && watch?.active && (
                    <span className="watchDot" role="img" aria-label="Suivi en cours" />
                  )}
                </button>
              </React.Fragment>
            )
          })}
        </nav>
        <div className="asidefoot">
          <button className={page === 6 ? "current" : ""} onClick={() => go(6)}>
            <Settings2 />
            Réglages
          </button>
          <Btn
            title={dark ? "Thème clair" : "Thème sombre"}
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
            title={pin ? "Détacher la fenêtre" : "Toujours au premier plan"}
            onClick={async () => {
              try {
                await win.setAlwaysOnTop(!pin)
                setPin(!pin)
              } catch {
                notify("Épinglage indisponible.")
              }
            }}
          >
            {pin ? <PinOff /> : <Pin />}
          </button>
          <button title="Réduire" onClick={() => win.minimize()}>
            <Minus />
          </button>
          <button title="Agrandir ou restaurer" onClick={() => win.toggleMaximize()}>
            <Square />
          </button>
          <button title="Fermer Plume" onClick={() => win.close()}>
            <X />
          </button>
        </div>
        <div className="heading row">
          {currentScan && <Btn icon={ArrowLeft} title="Retour" action={closeScan} />}
          {currentScan?.removed ? (
            <div className="removedTitle">
              <h1 title={pageTitle}>{pageTitle}</h1>
              <small role="status">
                <Check />
                Entrée retirée de Windows
              </small>
            </div>
          ) : (
            <h1 title={pageTitle}>{pageTitle}</h1>
          )}
          <i />
          {currentScan && (
            <div className="row scanControls">
              {(currentScan.app || currentScan.fields.query) && (
                <select
                  aria-label="Mode de recherche"
                  value={currentScan.mode}
                  onChange={(e) => loadScan({ ...currentScan, mode: e.target.value as Mode })}
                >
                  <option value="standard">Recherche ciblée</option>
                  <option value="deep">Recherche approfondie</option>
                  {(currentScan.allowManual || currentScan.fields.query) && (
                    <option value="force">Retrait manuel</option>
                  )}
                </select>
              )}
              <Btn
                title="Réanalyser · F5"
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
                  label="Identifier"
                  icon={Crosshair}
                  title="Identifier une application"
                  action={() => {}}
                />,
                <>
                  <button
                    className="dragTarget"
                    title="Maintenez la cible et relâchez-la sur une fenêtre"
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
                    Glisser sur une fenêtre
                  </button>
                  <button onClick={() => identify(false)}>
                    <Crosshair />
                    Cibler une fenêtre
                  </button>
                  <button onClick={() => identify(true)}>
                    <FileSearch />
                    Choisir un fichier .exe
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
              title="Ouvrir le dossier de démarrage"
              icon={FolderOpen}
              action={() => tool("startupFolder")}
            />
          )}
          {page === 3 && (
            <Btn title="Ouvrir le dossier" icon={FolderOpen} action={() => tool("vault")} />
          )}
          {[0, 1, 3, 4].includes(page) && (
            <Btn
              title="Actualiser · F5"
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
                hint={field === "all" ? "Rechercher une application" : "Rechercher"}
                leading={menu(
                  "field",
                  <button
                    className="searchField"
                    title="Champ de recherche"
                    aria-label="Champ de recherche"
                    aria-expanded={popup === "field"}
                  >
                    {field === "all" ? <Search /> : searchFields[field]}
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
                      {searchFields[key]}
                    </button>
                  )),
                )}
              />
              <i />
              <div className="seg">
                {["Toutes", "Classiques", "Microsoft Store"].map((n, i) => (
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
                ))}
              </div>
              {menu(
                "status",
                <Btn title="Filtrer par état" icon={ListFilter} action={() => {}} />,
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
                    {statusLabels[state]}
                  </button>
                )),
              )}
              <Btn
                title={pref.layout === "grid" ? "Vue liste" : "Vue mosaïque"}
                icon={pref.layout === "grid" ? List : Grid2X2}
                action={() => settings({ layout: pref.layout === "grid" ? "list" : "grid" })}
              />
              {menu(
                "cols",
                <Btn title="Colonnes" icon={Columns3} action={() => {}} />,
                <>
                  {(Object.keys(labels) as Column[]).slice(1).map((k) => (
                    <button
                      key={k}
                      onClick={() =>
                        settings({ columns: { ...pref.columns, [k]: !pref.columns[k] } })
                      }
                    >
                      <Check style={{ opacity: pref.columns[k] ? 1 : 0 }} />
                      {labels[k]}
                    </button>
                  ))}
                  <hr />
                  <button onClick={() => settings({ dense: !pref.dense })}>
                    <Check style={{ opacity: pref.dense ? 1 : 0 }} />
                    Vue compacte
                  </button>
                </>,
              )}
            </div>
            {statusFilter !== "all" && (
              <div className="strip row">
                <ListFilter />
                {statusLabels[statusFilter]}
                <i />
                <Btn
                  title="Retirer le filtre"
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
                <Btn label="Tout afficher" action={resetTerms} style="flat" />
              </div>
            )}
            {storeError && (
              <div className="strip row">
                <TriangleAlert />
                Inventaire Microsoft Store indisponible
                <i />
                <Btn label="Réessayer" action={refresh} style="flat" />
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
                    label="Sélectionner les applications désinstallables"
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
                      title={k === "bytes" ? "Taille déclarée par l’éditeur" : labels[k]}
                    >
                      {labels[k]}
                      {sort === k && (reverse ? <ArrowDown /> : <ArrowUp />)}
                    </button>
                  ))}
                </div>
                <div className="scroll" ref={list}>
                  {!shown.length ? (
                    <Empty icon={loading || storeLoading ? LoaderCircle : Search}>
                      {loading || storeLoading
                        ? "Lecture de Windows…"
                        : match
                          ? "Aucune installation associée"
                          : "Aucune application trouvée"}
                      {!loading && !storeLoading && (
                        <Btn label="Réinitialiser" action={resetTerms} />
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
                          (active?.id === a.id
                            ? "selected"
                            : batch.includes(a.id)
                              ? "checked"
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
                            label={"Sélectionner " + a.name}
                            set={(shift) => checkApp(a.id, shift)}
                          />
                        ) : (
                          <span
                            className="locked"
                            title={a.missing ? "Désinstalleur introuvable" : "Géré par Windows"}
                          >
                            {a.missing ? <TriangleAlert /> : <ShieldCheck />}
                          </span>
                        )}
                        {columns.map((k) =>
                          k === "name" ? (
                            <div className="name" key={k}>
                              <Logo item={a} src={logos[a.id]} />
                              <div className="ntext">
                                <button
                                  className="entryHit ellipsis"
                                  title={a.name}
                                  aria-pressed={a.id === active?.id}
                                  aria-label={"Détails de " + a.name}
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
                        {chosen.length} sélectionnée{chosen.length > 1 ? "s" : ""} <X />
                      </button>
                      <i />
                      <Btn
                        style="danger"
                        label="Désinstaller"
                        icon={Trash2}
                        action={() => ask(chosen)}
                      />
                    </>
                  ) : (
                    <span>
                      {shown.length} application{shown.length === 1 ? "" : "s"}
                    </span>
                  )}
                </div>
              </div>
              {active && (
                <Inspector
                  key={active.id}
                  item={active}
                  logo={logos[active.id]}
                  close={() => select("")}
                  remove={() => ask([active])}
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
              <SearchBox term={filter} set={setFilter} hint="Rechercher au démarrage" />
              <i />
              <Btn
                label="Paramètres Windows"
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
                    <span className="muted">{a.scope}</span>
                    {(a.parked || a.blocked) && (
                      <span className="note">
                        {a.parked ? "Suspendu" : "Désactivé dans Windows"}
                      </span>
                    )}
                    {a.command && (
                      <Btn
                        title="Copier la commande"
                        icon={Copy}
                        style="flat tiny"
                        action={() => copy(a.command)}
                      />
                    )}
                    {a.writable ? (
                      <Switch
                        label={"Démarrage de " + a.name}
                        enabled={!a.parked}
                        set={() =>
                          work("Démarrage", async () => {
                            await invoke("startup_toggle", { id: a.id, command: a.command })
                            aux(1)
                          })
                        }
                      />
                    ) : (
                      <Btn
                        title="Gérer dans Windows"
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
                    <span className="muted">{a.scope}</span>
                    <span className="note">Raccourci</span>
                    <Btn title="Copier le chemin" icon={Copy} action={() => copy(a.path)} />
                  </div>
                ))}
              {!shortcuts.some((a) =>
                normalize(a.name + " " + a.path).includes(normalize(filter)),
              ) &&
                !starts.some((a) =>
                  normalize(a.name + " " + a.command).includes(normalize(filter)),
                ) && <Empty icon={Power}>Aucune entrée correspondante</Empty>}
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
            checkpoint={checkpoint}
            open={tool}
            notify={notify}
            level={pref.mode}
          />
        )}
        {currentScan && scan?.error && <Empty icon={TriangleAlert}>{scan.error}</Empty>}
        {((currentScan && !scan?.error) || page === 3) && (
          <Findings
            key={page + "-" + scan?.revision}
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
                    <small>{l.action}</small>
                  </div>
                  <span className="muted">{l.date}</span>
                </div>
              ))
            ) : (
              <Empty icon={History}>Aucune opération enregistrée</Empty>
            )}
          </div>
        )}
        {page === 5 && (
          <div className="generic scroll">
            <div className="toolSearch">
              <SearchBox term={filter} set={setFilter} hint="Rechercher un outil" />
            </div>
            <div className="tools">
              {systemTools
                .filter(([, n]) => normalize(n).includes(normalize(filter)))
                .map(([id, n, I]) => (
                  <button key={id} onClick={() => tool(id)}>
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
              <b>Apparence</b>
              <i />
              <div className="seg">
                {(["auto", "light", "dark"] as const).map((theme, i) => (
                  <button
                    key={theme}
                    aria-pressed={pref.theme === theme}
                    className={pref.theme === theme ? "on" : ""}
                    onClick={() => settings({ theme })}
                  >
                    {["Système", "Clair", "Sombre"][i]}
                  </button>
                ))}
              </div>
            </div>
            <div className="item">
              <b>Vue compacte</b>
              <i />
              <Switch
                label="Vue compacte"
                enabled={pref.dense}
                set={() => settings({ dense: !pref.dense })}
              />
            </div>
            <div className="item">
              <b>Point de restauration avant chaque lot</b>
              <i />
              <Switch
                label="Point de restauration avant chaque lot"
                enabled={pref.checkpoint}
                set={() => settings({ checkpoint: !pref.checkpoint })}
              />
            </div>
            <div className="item">
              <b>Recherche de résidus</b>
              <i />
              <div className="seg">
                {(["standard", "deep"] as const).map((m) => (
                  <button
                    key={m}
                    aria-pressed={pref.mode === m}
                    className={pref.mode === m ? "on" : ""}
                    onClick={() => settings({ mode: m })}
                  >
                    {m === "standard" ? "Ciblée" : "Approfondie"}
                  </button>
                ))}
              </div>
            </div>
            <div
              className="item"
              title="Recherche les résidus après le retrait d’une seule application."
            >
              <b>Analyse automatique après désinstallation</b>
              <i />
              <Switch
                label="Analyse automatique après désinstallation"
                description="Pour une seule application à la fois."
                enabled={pref.after}
                set={() => settings({ after: !pref.after })}
              />
            </div>
            <div className="item">
              <b>Exclusions{pref.ignored.length > 0 && ` (${pref.ignored.length})`}</b>
              <i />
              <Btn label="Gérer" action={() => show("exclusions")} />
            </div>
            <div className="item">
              <b>Données locales</b>
              <i />
              <Btn icon={FolderOpen} label="Ouvrir le dossier" action={() => tool("data")} />
            </div>
            <button type="button" className="item info" onClick={() => show("about")}>
              <img src={mark} width="21" alt="" />
              À propos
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
            Afficher les détails
          </button>
          {context.app.location && (
            <button
              role="menuitem"
              onClick={() =>
                invoke("open_app", { id: context.app.id }).catch((e) => notify(String(e)))
              }
            >
              <FolderOpen />
              Ouvrir le dossier
            </button>
          )}
          <button
            role="menuitem"
            onClick={() => copy(context.app.name + " " + context.app.version)}
          >
            <Copy />
            Copier le nom et la version
          </button>
          {context.app.key && (
            <button
              role="menuitem"
              onClick={() =>
                work("Sauvegarde", async () =>
                  notify(await invoke<string>("export_application", { id: context.app.id })),
                )
              }
            >
              <Download />
              Exporter la clé .reg
            </button>
          )}
          <hr />
          <button role="menuitem" onClick={() => analyze(context.app, "deep")}>
            <FolderSearch />
            Recherche approfondie
          </button>
          {!context.app.protected && (
            <button role="menuitem" onClick={() => ask([context.app])}>
              <Trash2 />
              Désinstaller…
            </button>
          )}
        </div>
      )}
      {modal === "about" && (
        <Dialog title="À propos" close={() => show("")}>
          <div className="row aboutPlume">
            <img src={mark} width="44" alt="" />
            <div>
              <b>Plume 0.6.0</b>
              <small>Windows x64 · MIT</small>
            </div>
          </div>
        </Dialog>
      )}
      {modal === "uninstall" && (
        <Dialog
          title={
            queue.length === 1
              ? "Désinstaller cette application ?"
              : "Désinstaller ces applications ?"
          }
          close={() => show("")}
        >
          <div
            className="dialogList"
            tabIndex={0}
            role="group"
            aria-label="Applications sélectionnées"
          >
            {queue.map((a) => (
              <div key={a.id} className="item">
                <Logo item={a} src={logos[a.id]} />
                <div className="flex">
                  <b className="ellipsis">{a.name}</b>
                  <small className="ellipsis">
                    {[a.publisher, a.version || a.kind].filter(Boolean).join(" · ")}
                  </small>
                </div>
              </div>
            ))}
          </div>
          {notes.map(({ id, text, label }) => (
            <div key={id} className="uninstallNote" role="note">
              <span>{text}</span>{" "}
              <button className="link" onClick={() => tool(id)}>
                {label}
                <ArrowUpRight aria-hidden="true" />
              </button>
            </div>
          ))}
          <p>
            {queue.length > 1 && "Confirmez chaque désinstallation séparément. "}
            Le désinstalleur peut effacer des données hors quarantaine.
          </p>
          <label className="row pointRow">
            <CheckBox
              checked={withPoint}
              set={() => setPoint(!withPoint)}
              label="Créer un point de restauration"
            />
            Créer un point de restauration
          </label>
          <button className="link" onClick={() => tool("restore")}>
            <ShieldCheck />
            Protection du système
            <ArrowUpRight />
          </button>
          <div className="row footer">
            <i />
            <Btn label="Annuler" action={() => show("")} />
            <Btn label="Continuer" style="danger" action={remove} />
          </div>
        </Dialog>
      )}
      {(modal === "result" || modal === "errors" || modal === "blocked") && (
        <Dialog
          title={
            modal === "blocked"
              ? "Point de restauration indisponible"
              : modal === "errors"
                ? "Éléments non déplacés"
                : "Résultat"
          }
          close={() => show("")}
        >
          <div className="dialogList" tabIndex={0} role="group" aria-label="Détails">
            {(modal === "errors" ? fileErrors : status).map((s, i) => (
              <p key={i}>{s}</p>
            ))}
            {modal === "result" && resultError && <p role="alert">{resultError}</p>}
            {modal === "result" &&
              queue.map((a) => (
                <button
                  className="link"
                  key={a.id}
                  onClick={() => {
                    show("")
                    analyze(a, pref.mode, true)
                  }}
                >
                  <FolderSearch />
                  Résidus · {a.name}
                </button>
              ))}
          </div>
          <div className="row footer">
            <i />
            <Btn label="Fermer" action={() => show("")} />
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
              placeholder="Chemin complet ou clé de registre"
              aria-label="Chemin à exclure"
              value={exclusionInput}
              onChange={(e) => setExclusionInput(e.target.value)}
            />
            <button
              type="submit"
              className="btn primary"
              disabled={!nextPath || pref.ignored.includes(nextPath)}
            >
              Ajouter
            </button>
          </form>
          <div className="dialogList">
            {pref.ignored.map((path) => (
              <div className="item" key={path}>
                <span className="flex break">{path}</span>
                <Btn
                  title="Retirer l’exclusion"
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
            Passez à la fenêtre à identifier · {countdown} s
            <Btn
              label="Annuler"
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
            <LoaderCircle className="spin" />
            <span role="status">{busy}</span>
            {canStop && (
              <Btn
                label="Arrêter après celle-ci"
                action={() => {
                  stopAfterCurrent.current = true
                  setCanStop(false)
                  notify("Le lot s’arrêtera après cette application.")
                }}
              />
            )}
            {interrupt && <Btn label="Annuler" action={cancelMeasurement} />}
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
createRoot(document.getElementById("root")!).render(<App />)
