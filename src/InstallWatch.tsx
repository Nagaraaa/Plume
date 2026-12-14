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
import { formatSize, normalize } from "./model"
import "./watch.css"

export type WatchSummary = { startedAt: string; scanned: number; partial: boolean }
const kinds = {
  file: ["Fichier", File],
  directory: ["Dossier", Folder],
  registration: ["Application", Package],
  registry: ["Registre", Database],
} as const
const changes = {
  added: ["Ajouts", "Ajout", CirclePlus],
  changed: ["Modifications", "Modification", FileDiff],
  removed: ["Retraits", "Retrait", CircleMinus],
} as const
type Change = keyof typeof changes
const status = {
  present: ["Présent", CircleCheck],
  absent: ["Absent", CircleMinus],
  unknown: ["Invérifiable", CircleHelp],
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
const count = (n: number) => n.toLocaleString("fr-FR")
function totals(report: WatchReport) {
  const states = report.verification?.states
  const n = (value: keyof typeof status) => states?.filter((s) => s === value).length ?? 0
  const labels: [number, string][] = states
    ? [
        [n("present"), "présent"],
        [n("absent"), "absent"],
        [n("unknown"), "invérifiable"],
      ]
    : [
        [report.added, "ajout"],
        [report.changed, "modification"],
        [report.removed, "retrait"],
      ]
  return labels
    .filter(([total]) => total > 0)
    .map(([total, word]) => count(total) + " " + word + (total > 1 ? "s" : ""))
    .join(" · ")
}

export function InstallWatch({ state, run, retry, ...actions }: Props) {
  if (!state)
    return (
      <Empty icon={TriangleAlert}>
        Suivi indisponible
        <Btn label="Réessayer" action={retry} />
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
      <h2>{active ? "Lancez l’installation" : "Comparer avant et après"}</h2>
      <p>
        {active
          ? "Une fois l’installation terminée, revenez ici pour comparer."
          : "Démarrez le suivi avant d’ouvrir l’installateur. Plume relève les changements dans les dossiers d’applications et le registre."}
      </p>
      {active && (
        <div className="watchDetails" role="status">
          Premier relevé à {active.startedAt.slice(-8)} · {count(active.scanned)} éléments
          {active.partial && " · Partiel"}
        </div>
      )}
      <div className="row">
        {active && <Btn label="Annuler le suivi" action={() => run("cancel")} />}
        <Btn
          icon={active ? FileDiff : ScanLine}
          label={active ? "Comparer" : "Démarrer le suivi"}
          style="primary"
          action={() => run(active ? "finish" : "start")}
        />
      </div>
      {active && <small>Gardez Plume ouvert pendant l’installation.</small>}
    </section>
  )
}

function Changes({
  report,
  copy,
  exportMenu,
  run,
}: Pick<Props, "copy" | "exportMenu" | "run"> & { report: WatchReport }) {
  const { verification } = report
  const [filter, setFilter] = useState<"all" | Change | "present">("all")
  const [term, setTerm] = useState("")
  const visible = useMemo(() => {
    const query = normalize(term.trim())
    return report.items
      .map((item, index) => ({
        ...item,
        id: report.id + ":" + index,
        state: verification?.states[index],
      }))
      .filter(
        (item) =>
          (filter === "all" ||
            item.change === filter ||
            (filter === "present" && item.state === "present")) &&
          normalize(item.path + " " + kinds[item.kind][0]).includes(query),
      )
  }, [term, filter, report])
  const partial = report.before.partial || report.after.partial || verification?.partial
  const total = report.added + report.removed + report.changed
  const [from, to] = [report.before.startedAt, report.after.startedAt]
  return (
    <>
      <div className="filters row watchBar">
        <SearchBox hint="Filtrer les changements" term={term} set={setTerm} />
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
                  ? "Tout"
                  : key === "present"
                    ? "Encore présents"
                    : changes[key][0]}
              </button>
            ),
          )}
        </div>
        {exportMenu(visible.map((row) => row.id))}
      </div>
      <div className="results watchResults">
        <div className="summary row">
          <span role="status">
            {count(visible.length)} sur {count(total)}
          </span>
          <i />
          <span title={from + " → " + to}>
            {from.slice(0, 10) === to.slice(0, 10)
              ? from.slice(-8) + " → " + to.slice(-8)
              : from + " → " + to}
          </span>
          {verification && (
            <span title={verification.checkedAt}>
              · Vérifié à {verification.checkedAt.slice(-8)}
            </span>
          )}
        </div>
        {(partial || report.truncated) && (
          <div className="watchLimit row">
            <TriangleAlert />
            {[
              partial && "Certains emplacements n’ont pas pu être vérifiés.",
              report.truncated &&
                "Liste limitée à " + count(report.items.length) + " éléments.",
            ]
              .filter(Boolean)
              .join(" ")}
          </div>
        )}
        {visible.length === 0 ? (
          <Empty icon={FileDiff}>
            {total ? "Aucune correspondance" : "Aucun changement détecté"}
            {total > 0 && (
              <Btn
                icon={X}
                label="Réinitialiser"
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
              const [kind, Icon] = kinds[item.kind]
              const [, change, ChangeIcon] = changes[item.change]
              const [label, Status] = item.state ? status[item.state] : [change, ChangeIcon]
              const split = item.path.lastIndexOf("\\")
              return (
                <div className="item file" key={item.id}>
                  <Icon aria-label={kind} role="img" />
                  <div className="flex" title={item.path}>
                    <b className="ellipsis">{item.path.slice(split + 1) || item.path}</b>
                    <small className="ellipsis">
                      {split > 0 ? item.path.slice(0, split) : kind}
                    </small>
                  </div>
                  {item.kind === "file" && (
                    <span className="muted">{item.bytes ? formatSize(item.bytes) : "0 o"}</span>
                  )}
                  <span
                    className={"row watchChange " + (item.state || item.change)}
                    title={item.state ? "Ajout · " + label : undefined}
                  >
                    <Status aria-hidden="true" />
                    {label}
                  </span>
                  <Btn
                    title="Copier le chemin"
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
              ? "Un élément peut avoir été remplacé au même chemin."
              : "D’autres logiciels ont pu intervenir pendant le suivi."
          }
        >
          {totals(report)}
        </span>
        <i />
        {report.items.some((row) => row.change === "added") && (
          <Btn
            label={verification ? "Revérifier" : "Vérifier les ajouts"}
            icon={SearchCheck}
            action={() => run("verify")}
          />
        )}
        <Btn label="Nouveau suivi" icon={ScanLine} action={() => run("start")} />
      </div>
    </>
  )
}
