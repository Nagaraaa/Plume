import { useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  ShieldCheck,
  HardDrive,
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
import { scanLabels, type Source, type Mode } from "./model"
import { useI18n } from "./i18n"

const extensions = ["tmp", "temp", "log", "dmp", "old", "bak"]
export function Cleaner({
  scan,
  open,
  checkpoint,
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
  open: (id: string) => void
  checkpoint: () => void
  notify: (s: string) => void
  level: Mode
}) {
  const { t, term, number } = useI18n()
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
  return (
    <div className="generic scroll cleanPage">
      <div className="manual">
        <div className="row">
          <FolderSearch />
          <h3>{t("Résidus d’une application", "App leftovers")}</h3>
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
          <ChevronRight />
        </button>
        <button
          onClick={() => scan("recent", "standard")}
          className="cleanLine"
          title={t("Raccourcis uniquement", "Shortcuts only")}
        >
          <Files />
          <b className="flex">{term(scanLabels.recent)}</b>
          <ChevronRight />
        </button>
        <button
          onClick={() => scan("office", "standard")}
          className="cleanLine"
          title={t("Raccourcis locaux uniquement", "Local shortcuts only")}
        >
          <FileStack />
          <b className="flex">{term(scanLabels.office)}</b>
          <ChevronRight />
        </button>
      </div>
      <div className="row otherClean">
        <Btn
          icon={ShieldCheck}
          label={t("Créer un point de restauration", "Create a restore point")}
          action={checkpoint}
        />
        <Btn
          icon={BrushCleaning}
          label={t("Nettoyage de disque", "Disk Cleanup")}
          action={() => open("disk")}
        />
        <Btn icon={HardDrive} label={t("Stockage", "Storage")} action={() => open("storage")} />
      </div>
    </div>
  )
}
