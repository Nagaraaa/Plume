import { useMemo, useState, type ReactNode } from "react"
import {
  ArrowRight,
  CircleMinus,
  CirclePlus,
  Copy,
  CircleCheck,
  CircleHelp,
  Database,
  File,
  FileDiff,
  Folder,
  Package,
  ScanLine,
  SearchCheck,
  TriangleAlert,
  X,
} from "lucide-react"
import { Btn, Empty, SearchBox } from "./components"
import { normalize } from "./model"
import { useI18n } from "./i18n"
import "./watch.css"

export type WatchSummary = { startedAt: string; scanned: number; partial: boolean }
const kinds = {
  file: ["Fichier", "File", File],
  directory: ["Dossier", "Folder", Folder],
  registration: ["Application", "App", Package],
  registry: ["Registre", "Registry", Database],
} as const
const changes = {
  added: ["Ajout", "Added", CirclePlus],
  changed: ["Modification", "Modified", FileDiff],
  removed: ["Retrait", "Removed", CircleMinus],
} as const
type Change = keyof typeof changes
const status = {
  present: ["Présent", "Present", CircleCheck],
  absent: ["Absent", "Absent", CircleMinus],
  unknown: ["Invérifiable", "Unverified", CircleHelp],
} as const
type Entry = { path: string; kind: keyof typeof kinds; change: Change; bytes: number }
export type WatchReport = {
  id: string
  before: WatchSummary
  after: WatchSummary
  items: Entry[]
  truncated: boolean
  verification?: {
    checkedAt: string
    partial: boolean
    states: (keyof typeof status | null)[]
  }
} & Record<Change, number>
export type WatchState = { active: WatchSummary | null; report: WatchReport | null }
type Props = {
  state: WatchState | null
  run: (action: "start" | "finish" | "cancel" | "verify") => void
  retry: () => void
  copy: (s: string) => void
  exportMenu: (ids: string[]) => ReactNode
}
function Totals({ report }: { report: WatchReport }) {
  const { t, number } = useI18n()
  const states = report.verification?.states
  const n = (value: keyof typeof status) => states?.filter((s) => s === value).length ?? 0
  const labels: [number, string, string][] = states
    ? [
        [n("present"), "présent", "present"],
        [n("absent"), "absent", "absent"],
        [n("unknown"), "invérifiable", "unverified"],
      ]
    : [
        [report.added, "ajout", "added"],
        [report.changed, "modification", "modified"],
        [report.removed, "retrait", "removed"],
      ]
  return labels
    .filter(([total]) => total > 0)
    .map(([total, fr, en]) => number(total) + " " + t(fr + (total > 1 ? "s" : ""), en))
    .join(" · ")
}

export function InstallWatch({ state, run, retry, ...actions }: Props) {
  const { t, number } = useI18n()
  if (!state)
    return (
      <Empty icon={TriangleAlert}>
        {t("Suivi indisponible", "Tracking unavailable")}
        <Btn label={t("Réessayer", "Retry")} action={retry} />
      </Empty>
    )
  const { active, report } = state
  if (!active && report)
    return <Changes key={report.id} report={report} run={run} {...actions} />
  return (
    <section className="watchStart">
      <div className="watchDiagram" aria-hidden="true">
        <Folder />
        <ArrowRight />
        {active ? <ScanLine /> : <FileDiff />}
      </div>
      <h2>
        {active
          ? t("Installez l’application", "Install the app")
          : t("Repérer les changements d’une installation", "See what changes during installation")}
      </h2>
      <p>
        {active
          ? t(
              "Gardez Plume ouvert et cliquez sur « Comparer » à la fin de l’installation.",
              "Keep Plume open and click Compare when the installation finishes.",
            )
          : t(
              "Démarrez le suivi avant l’installation pour comparer ensuite les fichiers et le registre.",
              "Start tracking before installation to compare files and registry entries afterward.",
            )}
      </p>
      {active && (
        <div className="watchDetails" role="status">
          {t("Premier relevé à", "First snapshot at")} {active.startedAt.slice(-8)} ·{" "}
          {number(active.scanned)} {t("éléments", active.scanned === 1 ? "item" : "items")}
          {active.partial && t(" · Partiel", " · Partial")}
        </div>
      )}
      <div className="row">
        {active && (
          <Btn label={t("Annuler le suivi", "Cancel tracking")} action={() => run("cancel")} />
        )}
        <Btn
          icon={active ? FileDiff : ScanLine}
          label={active ? t("Comparer", "Compare") : t("Démarrer le suivi", "Start tracking")}
          style="primary"
          action={() => run(active ? "finish" : "start")}
        />
      </div>
    </section>
  )
}

function Changes({
  report,
  copy,
  exportMenu,
  run,
}: Pick<Props, "copy" | "exportMenu" | "run"> & { report: WatchReport }) {
  const { t, number, size, date } = useI18n()
  const { verification } = report
  const [filter, setFilter] = useState<"all" | Change | "present">("all")
  const [term, setTerm] = useState("")
  const visible = useMemo(() => {
    const query = normalize(term.trim())
    return report.items
      .map((item, index) => ({
        ...item,
        id: report.id + ":" + index,
        kindLabel: t(kinds[item.kind][0], kinds[item.kind][1]),
        state: verification?.states[index],
      }))
      .filter(
        (item) =>
          (filter === "all" ||
            item.change === filter ||
            (filter === "present" && item.state === "present")) &&
          normalize(item.path + " " + item.kindLabel).includes(query),
      )
  }, [term, filter, report, verification, t])
  const partial = report.before.partial || report.after.partial || verification?.partial
  const total = report.added + report.removed + report.changed
  const [from, to] = [report.before.startedAt, report.after.startedAt]
  const interval = date(from) + " → " + date(to)
  return (
    <>
      <div className="filters row watchBar">
        <SearchBox
          hint={t("Filtrer les changements", "Filter changes")}
          term={term}
          set={setTerm}
        />
        <i />
        <div className="seg">
          {(["all", "added", "changed", "removed", "present"] as const).map((key) =>
            key === "present" && !verification ? null : (
              <button
                key={key}
                className={filter === key ? "on" : ""}
                aria-pressed={filter === key}
                onClick={() => setFilter(key)}
              >
                {key === "all"
                  ? t("Tout", "All")
                  : key === "present"
                    ? t("Encore présents", "Still present")
                    : t(changes[key][0] + "s", changes[key][1])}
              </button>
            ),
          )}
        </div>
        {exportMenu(visible.map((row) => row.id))}
      </div>
      <div className="results watchResults">
        <div className="summary row">
          <span role="status">
            {number(visible.length)} {t("sur", "of")} {number(total)}
          </span>
          <i />
          <span title={interval}>
            {from.slice(0, 10) === to.slice(0, 10)
              ? from.slice(-8) + " → " + to.slice(-8)
              : interval}
          </span>
          {verification && (
            <span title={date(verification.checkedAt)}>
              · {t("Vérifié à", "Checked at")} {verification.checkedAt.slice(-8)}
            </span>
          )}
        </div>
        {(partial || report.truncated) && (
          <div className="watchLimit row">
            <TriangleAlert />
            {[
              partial &&
                t(
                  "Certains emplacements n’ont pas pu être vérifiés.",
                  "Some locations could not be checked.",
                ),
              report.truncated &&
                t("Liste limitée à ", "List limited to ") +
                  number(report.items.length) +
                  t(" éléments.", " items."),
            ]
              .filter(Boolean)
              .join(" ")}
          </div>
        )}
        {visible.length === 0 ? (
          <Empty icon={FileDiff}>
            {total
              ? t("Aucune correspondance", "No matches")
              : t("Aucun changement détecté", "No changes detected")}
            {total > 0 && (
              <Btn
                icon={X}
                label={t("Réinitialiser", "Reset")}
                action={() => {
                  setTerm("")
                  setFilter("all")
                }}
              />
            )}
          </Empty>
        ) : (
          <div className="scroll" key={term + ":" + filter}>
            {visible.map((item) => {
              const Icon = kinds[item.kind][2]
              const [fr, en, Status] = item.state ? status[item.state] : changes[item.change]
              const label = t(fr, en)
              const split = item.path.lastIndexOf("\\")
              return (
                <div className="item file" key={item.id}>
                  <Icon aria-label={item.kindLabel} role="img" />
                  <div className="flex" title={item.path}>
                    <b className="ellipsis">{item.path.slice(split + 1) || item.path}</b>
                    <small className="ellipsis">
                      {split > 0 ? item.path.slice(0, split) : item.kindLabel}
                    </small>
                  </div>
                  {item.kind === "file" && (
                    <span className="muted">
                      {item.bytes ? size(item.bytes) : t("0 octet", "0 B")}
                    </span>
                  )}
                  <span
                    className={"row watchChange " + (item.state || item.change)}
                    title={item.state ? t("Ajout · ", "Added · ") + label : undefined}
                  >
                    <Status aria-hidden="true" />
                    {label}
                  </span>
                  <Btn
                    title={t("Copier le chemin", "Copy path")}
                    icon={Copy}
                    style="flat"
                    action={() => copy(item.path)}
                  />
                </div>
              )
            })}
          </div>
        )}
      </div>
      <div className="row status actions watchFooter">
        <span
          title={
            verification
              ? t(
                  "Un élément peut avoir été remplacé au même chemin.",
                  "An item at the same path may have been replaced.",
                )
              : t(
                  "D’autres logiciels ont pu intervenir pendant le suivi.",
                  "Other apps may have made changes during tracking.",
                )
          }
        >
          <Totals report={report} />
          <small>{t("Attribution non vérifiée", "Ownership unverified")}</small>
        </span>
        <i />
        {report.items.some((row) => row.change === "added") && (
          <button
            type="button"
            className="btn"
            title={t(
              "Vérifier quels chemins existent encore après la désinstallation.",
              "Check which paths still exist after uninstalling the app.",
            )}
            onClick={() => run("verify")}
          >
            <SearchCheck />
            {verification
              ? t("Revérifier", "Check again")
              : t("Vérifier les ajouts", "Verify additions")}
          </button>
        )}
        <Btn
          label={t("Nouveau suivi", "New tracking session")}
          icon={ScanLine}
          action={() => run("start")}
        />
      </div>
    </>
  )
}
