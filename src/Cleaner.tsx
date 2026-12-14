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
import type { Source, Mode } from "./model"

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
          <h3>Résidus d’une application</h3>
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
              placeholder="Nom de l’application"
              value={name}
              onChange={(e) => {
                setName(e.target.value)
                setPicked(null)
              }}
              aria-label="Nom de l’application"
              maxLength={150}
            />
            {picked && (
              <Btn
                title="Effacer la cible"
                icon={X}
                action={() => {
                  setName("")
                  setPicked(null)
                }}
                style="flat"
              />
            )}
            <Btn
              title="Choisir un fichier .exe"
              icon={AppWindow}
              action={() => choose(true)}
              style="flat"
            />
            <Btn
              title="Choisir un dossier"
              icon={FolderOpen}
              action={() => choose(false)}
              style="flat"
            />
          </div>
          <select
            aria-label="Mode de recherche"
            value={mode}
            onChange={(e) => setMode(e.target.value as Mode)}
          >
            <option value="standard">Ciblée</option>
            <option value="deep">Approfondie</option>
            <option value="force">Retrait manuel</option>
          </select>
          <button className="btn primary" type="submit" disabled={name.trim().length < 3}>
            Rechercher
          </button>
        </form>
        {picked && (
          <small className="pickedPath" title={picked.path}>
            {picked.path}
          </small>
        )}
        {mode === "force" && !picked && <small>Aucun désinstalleur ne sera lancé.</small>}
      </div>
      <div className="sweep">
        <div className="row cleanLine">
          <Timer />
          <div className="flex">
            <b>Fichiers temporaires</b>
            {types.length !== extensions.length && (
              <small>
                {types.length} type{types.length > 1 ? "s" : ""} sur {extensions.length}
              </small>
            )}
          </div>
          <button
            className="btn square"
            title="Types de fichiers"
            aria-label="Types de fichiers"
            aria-expanded={editTypes}
            onClick={() => showTypes(!editTypes)}
          >
            <SlidersHorizontal />
          </button>
          <select
            aria-label="Ancienneté minimale"
            value={days}
            onChange={(e) => setDays(Number(e.target.value))}
          >
            {[7, 30, 90].map((d) => (
              <option key={d} value={d}>
                {d} jours ou plus
              </option>
            ))}
          </select>
          <Btn
            icon={ScanLine}
            label="Analyser"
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
            <small>Les fichiers consultés depuis moins de 24 h sont exclus.</small>
          </div>
        )}
        <button onClick={() => scan("browsers", "standard")} className="cleanLine">
          <Globe />
          <div className="flex">
            <b>Caches des navigateurs</b>
            <small>Chrome, Edge, Firefox, Brave, Opera, Vivaldi et Chromium</small>
          </div>
          <ChevronRight />
        </button>
        <button onClick={() => scan("recent", "standard")} className="cleanLine">
          <Files />
          <div className="flex">
            <b>Documents récents Windows</b>
            <small>Raccourcis uniquement</small>
          </div>
          <ChevronRight />
        </button>
        <button onClick={() => scan("office", "standard")} className="cleanLine">
          <FileStack />
          <div className="flex">
            <b>Documents récents Office</b>
            <small>Raccourcis locaux uniquement</small>
          </div>
          <ChevronRight />
        </button>
      </div>
      <div className="row otherClean">
        <Btn icon={ShieldCheck} label="Créer un point de restauration" action={checkpoint} />
        <Btn icon={BrushCleaning} label="Nettoyage de disque" action={() => open("disk")} />
        <Btn icon={HardDrive} label="Stockage" action={() => open("storage")} />
      </div>
    </div>
  )
}
