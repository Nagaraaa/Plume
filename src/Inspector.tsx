import { useRef, useState } from "react"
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
import { BattleNetDownload } from "./BattleNet"
import { AppInfo, isWow, manualReview, Mode, vendorGuide } from "./model"
import { useI18n } from "./i18n"

type Props = {
  item: AppInfo
  selecting: boolean
  close: () => void
  remove: () => void
  help: () => void
  openSettings: () => void
  analyze: (mode: Mode) => void
  copy: (s: string) => void
  notify: (s: string) => void
  mode: Mode
}
export function Inspector({
  item: a,
  selecting,
  close,
  remove,
  help,
  openSettings,
  analyze,
  copy,
  notify,
  mode,
}: Props) {
  const { t, term, date, size } = useI18n()
  type Metric = { bytes: number; partial: boolean }
  const [metric, measure] = useState<Metric | null>(null),
    [running, run] = useState(""),
    [levelMenu, toggleLevels] = useState(false)
  const optionsButton = useRef<HTMLButtonElement>(null)
  const optionsTitle = t("Options de recherche", "Scan options")
  async function perform(task: string) {
    if (running) return
    run(task)
    try {
      if (task === "inspect_install") {
        measure(await invoke<Metric>(task, { id: a.id }))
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
    <div className="inspector" aria-label={t("Fiche de l’application", "App details")}>
      <div className="row profileBar">
        <span className="tag">{a.kind === "Store" ? "Microsoft Store" : term(a.kind)}</span>
        <small>{term(a.scope)}</small>
        <i />
        <Btn
          icon={PanelRightClose}
          title={t("Fermer les détails", "Close details")}
          style="flat"
          action={close}
        />
      </div>
      <div className="idblock">
        <Logo item={a} />
        <div>
          <h2>{a.name}</h2>
          <small>{a.publisher}</small>
        </div>
      </div>
      <div className="pair">
        <Detail label="Version" value={a.version} />
        <Detail label={t("Installation", "Installed")} value={date(a.when)} />
        <Detail label={t("Taille déclarée", "Reported size")} value={size(a.bytes)} />
        <div className="field">
          <small>{t("Sur le disque", "On disk")}</small>
          {metric ? (
            <div>
              {metric.partial ? "≥ " : ""}
              {metric.bytes ? size(metric.bytes) : t("0 octet", "0 B")}
            </div>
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
              {t("Mesurer", "Measure")}
            </button>
          ) : (
            "—"
          )}
        </div>
      </div>
      {a.location && (
        <div className="folderLine">
          <small>{t("Emplacement", "Location")}</small>
          <div className="row">
            <button title={a.location} className="pathLink" onClick={() => perform("open_app")}>
              <FolderOpen />
              <span>{a.location}</span>
            </button>
            <Btn
              title={t("Copier le chemin", "Copy path")}
              icon={Copy}
              style="flat tiny"
              action={() => copy(a.location)}
            />
          </div>
          {a.shared && (
            <div className="sharedFolder">
              {t("Dossier partagé avec", "Folder shared with")} {a.shared}
            </div>
          )}
        </div>
      )}
      {a.missing && (
        <div className="caution">
          <TriangleAlert />
          {t("Désinstalleur introuvable", "Uninstaller not found")}
        </div>
      )}
      {a.missing && a.blizzard === "launcher" && <BattleNetDownload />}
      {a.protected && vendorGuide(a) && (
        <button className="link" disabled={!!running} onClick={help}>
          {t("Aide à la désinstallation", "Uninstall help")}
        </button>
      )}
      <details>
        <summary>{t("Détails techniques", "Technical details")}</summary>
        {a.website && <Detail label={t("Site web", "Website")} value={a.website} copy={copy} />}
        {a.comments && <Detail label={t("Commentaire", "Comment")} value={a.comments} />}
        <Detail
          label={a.family ? t("Famille du paquet", "Package family") : term("Registre")}
          value={a.family || a.key}
          copy={copy}
        />
        {a.uninstall && (
          <Detail
            label={t("Commande déclarée", "Registered command")}
            value={a.uninstall}
            copy={copy}
          />
        )}
        {a.key && (
          <button
            className="link"
            disabled={!!running}
            onClick={() => perform("export_application")}
          >
            <Download />
            {t("Exporter la clé .reg", "Export key as .reg")}
          </button>
        )}
      </details>
      {!selecting && a.repairable && (
        <button
          className="minorAction"
          title={t("Réparer avec Windows Installer", "Repair with Windows Installer")}
          disabled={!!running}
          onClick={() => perform("repair")}
        >
          <Wrench />
          {running === "repair" ? t("Réparation…", "Repairing…") : t("Réparer", "Repair")}
        </button>
      )}
      {!selecting && <div
        className="bottom"
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget)) toggleLevels(false)
        }}
        onKeyDown={(e) => {
          if (!levelMenu || e.key !== "Escape") return
          e.preventDefault()
          e.stopPropagation()
          toggleLevels(false)
          optionsButton.current?.focus({ preventScroll: true })
        }}
      >
        {levelMenu && (
          <div className="choices">
            <button onClick={() => analyze("standard")}>
              <FolderSearch />
              Normal
            </button>
            <button onClick={() => analyze("deep")}>
              <ScanLine />
              {t("Avancé", "Advanced")}
            </button>
            {manualReview(a) && !a.protected && (
              <button onClick={() => analyze("force")}>
                <Wrench />
                {term("Retrait manuel")}
              </button>
            )}
          </div>
        )}
        <div className="split">
          <Btn
            icon={FolderSearch}
            label={t("Rechercher les résidus", "Scan for leftovers")}
            disabled={!!running}
            action={() => analyze(mode)}
          />
          <button
            ref={optionsButton}
            type="button"
            className="btn square"
            aria-label={optionsTitle}
            title={optionsTitle}
            aria-expanded={levelMenu}
            onClick={() => toggleLevels(!levelMenu)}
          >
            <ChevronDown />
          </button>
        </div>
        {a.protected ? (
          a.missing && isWow(a) ? (
            <Btn
              label={t("Désinstaller avec Battle.net", "Uninstall with Battle.net")}
              icon={ArrowUpRight}
              disabled={!!running}
              action={remove}
            />
          ) : manualReview(a) ? (
            <Btn
              label={t("Examiner l’entrée orpheline", "Review orphaned entry")}
              icon={Wrench}
              action={() => analyze("force")}
            />
          ) : (
            <Btn
              label={t("Gérer dans Windows", "Manage in Windows")}
              icon={ArrowUpRight}
              action={openSettings}
            />
          )
        ) : (
          <Btn
            disabled={!!running}
            label={t("Désinstaller", "Uninstall")}
            icon={Trash2}
            style="primary"
            action={remove}
          />
        )}
      </div>}
    </div>
  )
}
