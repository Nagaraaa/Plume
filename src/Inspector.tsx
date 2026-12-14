import { useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  PanelRightClose,
  ArrowUpRight,
  Download,
  FolderSearch,
  FolderOpen,
  HardDrive,
  ScanLine,
  Trash2,
  Wrench,
  TriangleAlert,
  Copy,
  ChevronDown,
  LoaderCircle,
} from "lucide-react"
import { Btn, Detail, Logo } from "./components"
import { AppInfo, displayDate, formatSize, manualReview, Mode } from "./model"

type Props = {
  item: AppInfo
  logo?: string
  close: () => void
  remove: () => void
  openSettings: () => void
  analyze: (mode: Mode) => void
  copy: (s: string) => void
  notify: (s: string) => void
  mode: Mode
}
export function Inspector({
  item: a,
  logo,
  close,
  remove,
  openSettings,
  analyze,
  copy,
  notify,
  mode,
}: Props) {
  const [metric, measure] = useState(""),
    [running, run] = useState(""),
    [levelMenu, toggleLevels] = useState(false)
  async function perform(task: string) {
    if (running) return
    run(task)
    try {
      if (task === "inspect_install") {
        const v = await invoke<{ bytes: number; partial: boolean }>(task, { id: a.id })
        measure((v.partial ? "≥ " : "") + (v.bytes ? formatSize(v.bytes) : "0 o"))
      } else {
        const answer = await invoke<string | undefined>(task, { id: a.id })
        if (answer) notify(answer)
      }
    } catch (e) {
      notify(String(e))
    } finally {
      run("")
    }
  }
  return (
    <div className="inspector" aria-label="Fiche de l’application">
      <div className="row profileBar">
        <span className="tag">{a.kind === "Store" ? "Microsoft Store" : a.kind}</span>
        <small>{a.scope}</small>
        <i />
        <Btn icon={PanelRightClose} title="Fermer les détails" style="flat" action={close} />
      </div>
      <div className="idblock">
        <Logo item={a} src={logo} />
        <div>
          <h2>{a.name}</h2>
          <small>{a.publisher}</small>
        </div>
      </div>
      <div className="pair">
        <Detail label="Version" value={a.version} />
        <Detail label="Installation" value={displayDate(a.when)} />
        <Detail label="Taille déclarée" value={formatSize(a.bytes)} />
        <div className="field">
          <small>Sur le disque</small>
          {metric ? (
            <div>{metric}</div>
          ) : a.location ? (
            <button
              className="link"
              disabled={!!running}
              onClick={() => perform("inspect_install")}
            >
              {running === "inspect_install" ? (
                <LoaderCircle className="spin" />
              ) : (
                <HardDrive />
              )}
              Mesurer
            </button>
          ) : (
            "—"
          )}
        </div>
      </div>
      {a.location && (
        <div className="folderLine">
          <small>Emplacement</small>
          <div className="row">
            <button title={a.location} className="pathLink" onClick={() => perform("open_app")}>
              <FolderOpen />
              <span>{a.location}</span>
            </button>
            <Btn
              title="Copier le chemin"
              icon={Copy}
              style="flat tiny"
              action={() => copy(a.location)}
            />
          </div>
          {a.shared && <div className="sharedFolder">Dossier partagé avec {a.shared}</div>}
        </div>
      )}
      {a.missing && (
        <div className="caution">
          <TriangleAlert />
          Désinstalleur introuvable
        </div>
      )}
      <details>
        <summary>Détails techniques</summary>
        {a.website && <Detail label="Site web" value={a.website} copy={copy} />}
        {a.comments && <Detail label="Commentaire" value={a.comments} />}
        <Detail
          label={a.family ? "Famille du paquet" : "Registre"}
          value={a.family || a.key}
          copy={copy}
        />
        {a.uninstall && <Detail label="Commande déclarée" value={a.uninstall} copy={copy} />}
        {a.key && (
          <button
            className="link"
            disabled={!!running}
            onClick={() => perform("export_application")}
          >
            <Download />
            Exporter la clé .reg
          </button>
        )}
      </details>
      {a.repairable && (
        <button
          className="minorAction"
          title="Réparer avec Windows Installer"
          disabled={!!running}
          onClick={() => perform("repair")}
        >
          <Wrench />
          {running === "repair" ? "Réparation…" : "Réparer"}
        </button>
      )}
      <div className="bottom">
        {levelMenu && (
          <div
            className="choices"
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.stopPropagation()
                toggleLevels(false)
              }
            }}
          >
            <button onClick={() => analyze("standard")}>
              <FolderSearch />
              Recherche ciblée
            </button>
            <button onClick={() => analyze("deep")}>
              <ScanLine />
              Recherche approfondie
            </button>
            {manualReview(a) && !a.protected && (
              <button onClick={() => analyze("force")}>
                <Wrench />
                Retrait manuel
              </button>
            )}
          </div>
        )}
        <div className="split">
          <Btn
            icon={FolderSearch}
            label="Rechercher les résidus"
            disabled={!!running}
            action={() => analyze(mode)}
          />
          <Btn
            icon={ChevronDown}
            title="Options de recherche"
            action={() => toggleLevels(!levelMenu)}
          />
        </div>
        {a.protected ? (
          manualReview(a) ? (
            <Btn
              label="Examiner l’entrée orpheline"
              icon={Wrench}
              action={() => analyze("force")}
            />
          ) : (
            <Btn label="Gérer dans Windows" icon={ArrowUpRight} action={openSettings} />
          )
        ) : (
          <Btn
            disabled={!!running}
            label="Désinstaller"
            icon={Trash2}
            style="primary"
            action={remove}
          />
        )}
      </div>
    </div>
  )
}
