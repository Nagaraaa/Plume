import { useEffect, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  History,
  ScanLine,
  SlidersHorizontal,
  FolderOpen,
  AppWindow,
  X,
  Files,
  Globe,
  Timer,
  BrushCleaning,
  FolderSearch,
  ChevronRight,
  FileStack,
} from "lucide-react"
import { Btn, toggle } from "./components"
import { scanLabels, type AppInfo, type Log, type Source, type Mode } from "./model"
import {
  recentTargets,
  unconfirmedTargets,
  type RecentTarget,
  type Removal,
  type SearchTarget,
} from "./removals"
import "./cleanup.css"
import { useI18n } from "./i18n"

const extensions = ["tmp", "temp", "log", "dmp", "old", "bak"]
export function Cleaner({
  scan,
  catalog,
  review,
  pending,
  files,
  setFiles,
  notify,
  level,
}: {
  scan: (
    scope: Source,
    mode: Mode,
    query?: string,
    days?: number,
    types?: string[],
    target?: string,
  ) => void
  catalog: AppInfo[]
  review: (target: SearchTarget) => void
  pending?: SearchTarget | null
  files: boolean
  setFiles: (files: boolean) => void
  notify: (s: string) => void
  level: Mode
}) {
  const { t, term, number, date } = useI18n()
  const [history, setHistory] = useState<Log[]>([])
  const [session, setSession] = useState<Removal[]>([])
  const [unavailable, setUnavailable] = useState(false)
  useEffect(() => {
    let active = true
    // Load independently: a missing history file cannot invalidate a live receipt.
    void Promise.allSettled([
      invoke<Removal[]>("recent_removals"),
      invoke<Log[]>("history"),
    ]).then(([live, log]) => {
      if (!active) return
      if (live.status === "fulfilled") setSession(live.value)
      if (log.status === "fulfilled") setHistory(log.value)
      setUnavailable(log.status === "rejected" || live.status === "rejected")
    })
    return () => {
      active = false
    }
  }, [])
  const unconfirmed = unconfirmedTargets(pending, history, catalog)
  const reviewing = new Set(unconfirmed.map((row) => row.name.trim().toLowerCase()))
  const recentApps = recentTargets(session, history, catalog).filter(
    (row) => !reviewing.has(row.name.trim().toLowerCase()),
  )
  const recent = t(
    "Les fichiers consultés depuis moins de 24 h sont exclus.",
    "Files accessed in the last 24 hours are excluded.",
  )
  const [types, setTypes] = useState(extensions)
  const [editTypes, showTypes] = useState(false)
  const [days, setDays] = useState(7),
    [name, setName] = useState(""),
    [mode, setMode] = useState<Mode>(level)
  type Choice = { name: string; path: string; token: string }
  const [picked, setPicked] = useState<Choice | null>(null)
  async function choose(executable: boolean) {
    try {
      const item = await invoke<Choice | null>("pick_target", { executable })
      if (item) {
        setName(item.name)
        setPicked(item)
      }
    } catch (e) {
      notify(String(e))
    }
  }
  function removalSection(title: string, rows: RecentTarget[]) {
    if (!rows.length) return null
    return (
      <section className="recentApps" aria-label={title}>
        <h3>{title}</h3>
        {rows.map(({ date: when, ...item }) => (
          <button
            type="button"
            key={item.name}
            className="row"
            onClick={() => review(item)}
            aria-description={
              item.preview
                ? t("Aperçu en lecture seule", "Read-only preview")
                : t("Rechercher les résidus", "Scan for leftovers")
            }
          >
            {item.preview ? <ScanLine /> : <History />}
            <b className="flex ellipsis" title={item.name}>
              {item.name}
            </b>
            <span className="recentDate">{when && date(when)}</span>
            <span className="recentAction">
              {item.preview
                ? t("Examiner", "Review")
                : item.removal
                  ? t("Analyser", "Scan")
                  : t("Par nom", "By name")}
            </span>
            <ChevronRight />
          </button>
        ))}
      </section>
    )
  }
  return (
    <div className="generic scroll cleanPage">
      <div className="cleanTabs">
        <button type="button" aria-pressed={!files} onClick={() => setFiles(false)}>
          <FolderSearch />
          {t("Résidus d’applications", "App leftovers")}
        </button>
        <button type="button" aria-pressed={files} onClick={() => setFiles(true)}>
          <BrushCleaning />
          {t("Fichiers et caches", "Files and caches")}
        </button>
      </div>
      {!files ? (
        <>
          <div className="manual">
            <div className="row">
              <h3>{t("Recherche manuelle", "Manual search")}</h3>
            </div>
            <form
              className="row"
              onSubmit={(e) => {
                e.preventDefault()
                if (name.trim().length >= 3)
                  scan("manual", mode, name.trim(), undefined, undefined, picked?.token)
              }}
            >
              <div className="queryBox">
                <input
                  placeholder={t("Nom de l’application", "App name")}
                  value={name}
                  onChange={(e) => {
                    setName(e.target.value)
                    setPicked(null)
                  }}
                  aria-label={t("Nom de l’application", "App name")}
                  maxLength={150}
                />
                {picked && (
                  <Btn
                    title={t("Effacer la cible", "Clear target")}
                    icon={X}
                    action={() => {
                      setName("")
                      setPicked(null)
                    }}
                    style="flat"
                  />
                )}
                <Btn
                  title={t("Choisir un fichier .exe", "Choose an .exe file")}
                  icon={AppWindow}
                  action={() => choose(true)}
                  style="flat"
                />
                <Btn
                  title={t("Choisir un dossier", "Choose a folder")}
                  icon={FolderOpen}
                  action={() => choose(false)}
                  style="flat"
                />
              </div>
              <select
                aria-label={t("Mode de recherche", "Scan mode")}
                value={mode}
                onChange={(e) => setMode(e.target.value as Mode)}
              >
                <option value="standard">{term("Ciblée")}</option>
                <option value="deep">{term("Approfondie")}</option>
                <option value="force">{term("Retrait manuel")}</option>
              </select>
              <button className="btn primary" type="submit" disabled={name.trim().length < 3}>
                {t("Rechercher", "Search")}
              </button>
            </form>
            {picked && (
              <small className="pickedPath" title={picked.path}>
                {picked.path}
              </small>
            )}
          </div>
          {unavailable && (
            <p role="status">
              {t("Historique incomplet.", "Some recent uninstalls are unavailable.")}
            </p>
          )}
          {removalSection(
            t("Désinstallations non confirmées", "Unconfirmed uninstalls"),
            unconfirmed,
          )}
          {removalSection(t("Désinstallations récentes", "Recent uninstalls"), recentApps)}
        </>
      ) : (
        <div className="sweep">
          <div className="row cleanLine">
            <Timer />
            <div className="flex" title={recent}>
              <b>{term(scanLabels.temp)}</b>
              {types.length !== extensions.length && (
                <small>
                  {t(
                    number(types.length) +
                      (types.length > 1 ? " types sur " : " type sur ") +
                      number(extensions.length),
                    number(types.length) + " of " + number(extensions.length) + " file types",
                  )}
                </small>
              )}
            </div>
            <button
              className="btn square"
              title={t("Types de fichiers", "File types")}
              aria-label={t("Types de fichiers", "File types")}
              aria-description={recent}
              aria-expanded={editTypes}
              onClick={() => showTypes(!editTypes)}
            >
              <SlidersHorizontal />
            </button>
            <select
              aria-label={t("Ancienneté minimale", "Minimum age")}
              value={days}
              onChange={(e) => setDays(Number(e.target.value))}
            >
              {[7, 30, 90].map((d) => (
                <option key={d} value={d}>
                  {number(d)} {t("jours ou plus", "days or older")}
                </option>
              ))}
            </select>
            <Btn
              icon={ScanLine}
              label={t("Analyser", "Scan")}
              disabled={!types.length}
              action={() => scan("temp", "standard", undefined, days, types)}
            />
          </div>
          {editTypes && (
            <div className="tempOptions">
              <div className="row">
                {extensions.map((ext) => (
                  <label key={ext}>
                    <input
                      type="checkbox"
                      checked={types.includes(ext)}
                      onChange={() => setTypes(toggle(types, ext))}
                    />
                    .{ext}
                  </label>
                ))}
              </div>
            </div>
          )}
          <button
            onClick={() => scan("browsers", "standard")}
            className="cleanLine"
            title={t(
              "Chrome, Edge, Firefox, Brave, Opera, Opera GX, Vivaldi et Chromium",
              "Chrome, Edge, Firefox, Brave, Opera, Opera GX, Vivaldi and Chromium",
            )}
          >
            <Globe />
            <b className="flex">{term(scanLabels.browsers)}</b>
            <span>{t("Analyser", "Scan")}</span>
            <ChevronRight />
          </button>
          <button
            onClick={() => scan("recent", "standard")}
            className="cleanLine"
            title={t("Raccourcis uniquement", "Shortcuts only")}
          >
            <Files />
            <b className="flex">{term(scanLabels.recent)}</b>
            <span className="recentDate">{t("Raccourcis uniquement", "Shortcuts only")}</span>
            <span>{t("Analyser", "Scan")}</span>
            <ChevronRight />
          </button>
          <button
            onClick={() => scan("office", "standard")}
            className="cleanLine"
            title={t("Raccourcis locaux uniquement", "Local shortcuts only")}
          >
            <FileStack />
            <b className="flex">{term(scanLabels.office)}</b>
            <span className="recentDate">{t("Raccourcis uniquement", "Shortcuts only")}</span>
            <span>{t("Analyser", "Scan")}</span>
            <ChevronRight />
          </button>
        </div>
      )}
    </div>
  )
}
