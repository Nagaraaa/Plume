import { useState, useMemo, type ReactNode } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  Archive,
  Trash2,
  Check,
  Undo2,
  ShieldCheck,
  Copy,
  FileText,
  Download,
  FolderOpen,
  RotateCcw,
  EyeOff,
  Database,
  Search,
  Globe,
  FileSymlink,
  Cpu,
  TriangleAlert,
} from "lucide-react"
import { Btn, Empty, CheckBox, SearchBox, toggle } from "./components"
import {
  Finding,
  formatSize,
  normalize,
  allowedRows,
  overlapsExclusion,
  findingCaption,
} from "./model"

const isSharedValue = (f: Finding) => f.category === "Valeur de registre"
const isSystem = (f: Finding) => f.category === "Référence système"
const isReference = (f: Finding) => isSystem(f) || isSharedValue(f)
const isRegistry = (f: Finding) => f.category === "Registre" || isSharedValue(f)

function ReadOnly({ note }: { note: string }) {
  const title = /lecture seule/i.test(note)
    ? note
    : ["Lecture seule", note].filter(Boolean).join(" · ")
  return (
    <span
      className="lock"
      role="img"
      aria-label="Lecture seule"
      aria-description={note.replace(/(?: · )?lecture seule$/i, "").trim() || undefined}
      title={title}
    >
      <ShieldCheck aria-hidden="true" />
    </span>
  )
}

type Props = {
  incomplete?: string[]
  saved: boolean
  items: Finding[]
  ignored: string[]
  exclude: (x: string[]) => void
  marks: string[]
  mark: (x: string[]) => void
  copy: (s: string) => void
  change: (restore: boolean, items: Finding[], bin: boolean) => void
  notify: (s: string) => void
  exportMenu: (ids: string[]) => ReactNode
  manage: () => void
}
export function Findings({
  incomplete = [],
  saved,
  items,
  ignored,
  exclude,
  marks,
  mark,
  copy,
  change,
  notify,
  exportMenu,
  manage,
}: Props) {
  const [term, search] = useState(""),
    [only, setOnly] = useState("all")
  const actionable = useMemo(
    () =>
      new Set(
        allowedRows(
          items.filter((f) => !isReference(f)),
          ignored,
          saved,
        ).map((f) => f.id),
      ),
    [items, ignored, saved],
  )
  const hasMix = !saved && actionable.size > 0 && actionable.size < items.length
  const filter = only === "available" && !hasMix ? "all" : only
  const visible = useMemo(
    () =>
      items.filter(
        (f) =>
          (filter === "available"
            ? actionable.has(f.id)
            : filter === "all" ||
              (filter === "system" && isSystem(f)) ||
              (filter === "reg" && isRegistry(f)) ||
              (filter === "files" && !isRegistry(f) && !isSystem(f))) &&
          normalize(f.path + " " + f.note + " " + f.category).includes(normalize(term)),
      ),
    [items, filter, term, actionable],
  )
  // Shared and system references never become cleanup targets.
  const entries = visible.filter((f) => !isReference(f))
  const shared = visible.filter(isSharedValue)
  const system = visible.filter(isSystem)
  const eligible = allowedRows(entries, ignored, saved)
  const selected = new Set(marks)
  const chosen = eligible.filter((f) => selected.has(f.id))
  const all = eligible.length > 0 && chosen.length === eligible.length
  const bytes = (arr: Finding[]) => arr.reduce((v, f) => v + f.bytes, 0)
  const hasKeys = items.some(isRegistry)
  const hasSystem = items.some(isSystem)
  const hasFiles = items.some((f) => !isRegistry(f) && !isSystem(f))
  const associations = shared.map((f) => (
    <div key={f.id} className="item file" style={{ minHeight: 44, paddingBlock: 5 }}>
      <ReadOnly note={f.note} />
      <Database />
      <div className="flex" title={f.path}>
        <b className="ellipsis">{f.path}</b>
        {shared.length <= 6 && findingCaption(f) && (
          <small className="ellipsis">{findingCaption(f)}</small>
        )}
      </div>
      <Btn title="Copier le chemin" icon={Copy} style="flat" action={() => copy(f.path)} />
    </div>
  ))
  function clearSelection() {
    mark([])
  }
  function ignore(f: Finding) {
    exclude(toggle(ignored, f.path.toLowerCase()))
    mark(marks.filter((id) => id !== f.id))
  }
  async function action(f: Finding) {
    try {
      if (f.category === "Registre") notify(await invoke<string>("backup_key", { id: f.id }))
      else await invoke("reveal", { id: f.id })
    } catch (e) {
      notify(String(e))
    }
  }
  const warning = incomplete.length ? "Vérification partielle · " + incomplete.join(" · ") : ""
  if (!items.length)
    return (
      <Empty icon={warning ? TriangleAlert : saved ? Archive : Check}>
        {saved ? "Quarantaine vide" : "Aucune correspondance"}
        {warning && <small>{warning}</small>}
      </Empty>
    )
  return (
    <>
      <div className="row filters findingBar">
        <SearchBox
          hint="Filtrer par chemin"
          term={term}
          set={(s) => {
            search(s)
            clearSelection()
          }}
        />
        <i />
        {(hasKeys || hasMix || (hasSystem && hasFiles)) && (
          <div className="seg">
            {[
              ["all", "Tout"],
              ...(hasFiles && (hasSystem || hasKeys) ? [["files", "Fichiers"]] : []),
              ...(hasKeys ? [["reg", "Registre"]] : []),
              ...(hasSystem ? [["system", "Système"]] : []),
              ...(hasMix ? [["available", "Déplaçables"]] : []),
            ].map(([key, title]) => (
              <button
                key={key}
                className={filter === key ? "on" : ""}
                aria-pressed={filter === key}
                onClick={() => {
                  setOnly(key)
                  clearSelection()
                }}
              >
                {title}
              </button>
            ))}
          </div>
        )}
        {exportMenu(visible.map((f) => f.id))}
      </div>
      <div className="results">
        <div className="summary row">
          {eligible.length > 0 && (
            <CheckBox
              label="Sélectionner les éléments disponibles"
              checked={all}
              set={() => mark(all ? [] : eligible.map((f) => f.id))}
            />
          )}
          <span>
            {visible.length} élément{visible.length === 1 ? "" : "s"}
          </span>
          <i />
          {bytes(visible) > 0 && (
            <span>
              {visible.some((f) => !isReference(f) && f.partial) ? "≥ " : ""}
              {formatSize(bytes(visible))}
              {saved ? " sur le disque" : ""}
            </span>
          )}
        </div>
        {warning && (
          <div className="watchLimit row" role="status">
            <TriangleAlert />
            {warning}
          </div>
        )}
        <div className="scroll">
          {!visible.length && (
            <Empty icon={Search}>
              Aucun résultat
              <Btn
                label="Réinitialiser"
                action={() => {
                  search("")
                  setOnly("all")
                  clearSelection()
                }}
              />
            </Empty>
          )}
          {entries.map((f) => {
            const exact = ignored.includes(f.path.toLowerCase())
            const off = !saved && overlapsExclusion(f.path, ignored),
              reg = f.category === "Registre"
            const can = saved || (f.movable && !off)
            const caption = saved
              ? (f.restoreOnly ? "Restauration uniquement · " : "") + f.date + " · " + f.path
              : off
                ? "Exclu"
                : findingCaption(f)
            const Icon = reg
              ? Database
              : f.category === "Cache web"
                ? Globe
                : f.category === "Temporaire" || f.category === "Copie du désinstalleur"
                  ? FileText
                  : f.category.startsWith("Récents") || f.category === "Raccourci"
                    ? FileSymlink
                    : FolderOpen
            return (
              <div
                key={f.id}
                className={
                  "item file " + (off ? "ignored" : selected.has(f.id) ? "checked" : "")
                }
              >
                {can ? (
                  <CheckBox
                    checked={selected.has(f.id)}
                    label={"Sélectionner " + f.path}
                    set={() => mark(toggle(marks, f.id))}
                  />
                ) : (
                  <ReadOnly note={off ? "Exclu" : f.note} />
                )}
                <Icon />
                <div
                  className="flex"
                  title={!caption && f.note ? f.path + "\n" + f.note : f.path}
                >
                  <b className="ellipsis">{saved ? f.name : f.path}</b>
                  {caption && (
                    <small className="ellipsis" title={f.note || undefined}>
                      {caption}
                    </small>
                  )}
                </div>
                {!reg && (
                  <span className="muted">
                    {f.partial ? "≥ " : ""}
                    {formatSize(f.bytes)}
                  </span>
                )}
                <div className="row fileActions">
                  {!saved && f.movable && (
                    <Btn
                      title={
                        off
                          ? exact
                            ? "Retirer l’exclusion"
                            : "Gérer les exclusions"
                          : "Exclure ce chemin"
                      }
                      icon={off ? Undo2 : EyeOff}
                      style="flat"
                      action={off && !exact ? manage : () => ignore(f)}
                    />
                  )}
                  <Btn
                    title="Copier le chemin"
                    icon={Copy}
                    style="flat"
                    action={() => copy(f.path)}
                  />
                  {!saved && (
                    <Btn
                      title={reg ? "Sauvegarder la clé en .reg" : "Afficher dans l’Explorateur"}
                      icon={reg ? Download : FolderOpen}
                      style="flat"
                      action={() => action(f)}
                    />
                  )}
                </div>
              </div>
            )
          })}
          {system.map((f) => (
            <div key={f.id} className="item file">
              <ReadOnly note={f.note} />
              <Cpu aria-hidden="true" />
              <div className="flex">
                <b>{f.path}</b>
                <small>{findingCaption({ ...f, partial: false })}</small>
              </div>
            </div>
          ))}
          {shared.length > 6 ? (
            <details open={only === "reg" || !!term || !entries.length}>
              <summary style={{ paddingInline: 17 }}>
                Références du registre ({shared.length})
              </summary>
              {associations}
            </details>
          ) : (
            associations
          )}
        </div>
      </div>
      <div className="row status actions">
        {chosen.length > 0 && (
          <span>
            {chosen.length} sélectionné{chosen.length > 1 ? "s" : ""}
            {bytes(chosen) > 0 ? " · " + formatSize(bytes(chosen)) : ""}
          </span>
        )}
        <i />
        {saved && (
          <Btn
            icon={Trash2}
            label="Corbeille"
            disabled={
              !chosen.length ||
              chosen.some(
                (f) =>
                  f.restoreOnly ||
                  f.category === "Registre" ||
                  (f.category === "Programme local" && !f.digest),
              )
            }
            action={() => change(true, chosen, true)}
          />
        )}
        <Btn
          icon={saved ? RotateCcw : Archive}
          label={saved ? "Restaurer" : "Mettre en quarantaine"}
          style="primary"
          disabled={!chosen.length}
          action={() => change(saved, chosen, false)}
        />
      </div>
    </>
  )
}
