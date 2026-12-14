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
import { useI18n } from "./i18n"
import { Finding, normalize, allowedRows, overlapsExclusion, findingCaption } from "./model"

const isSharedValue = (f: Finding) => f.category === "Valeur de registre"
const isSystem = (f: Finding) => f.category === "Référence système"
const isReference = (f: Finding) => isSystem(f) || isSharedValue(f)
const isRegistry = (f: Finding) => f.category === "Registre" || isSharedValue(f)

function ReadOnly({ note }: { note: string }) {
  const { t, term } = useI18n()
  const label = t("Lecture seule", "Read-only")
  const title = /lecture seule/i.test(note)
    ? term(note)
    : [label, term(note)].filter(Boolean).join(" · ")
  return (
    <span
      className="lock"
      role="img"
      aria-label={label}
      aria-description={term(note.replace(/(?: · )?lecture seule$/i, "").trim()) || undefined}
      title={title}
    >
      <ShieldCheck aria-hidden="true" />
    </span>
  )
}

type Props = {
  appScan: boolean
  preview?: boolean
  deepScan?: () => void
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
  appScan,
  preview,
  deepScan,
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
  const { t, term, size, date, number } = useI18n()
  const [query, search] = useState(""),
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
  const visible = useMemo(() => {
    const needle = normalize(query)
    return items.filter((f) => {
      const matches =
        filter === "available"
          ? actionable.has(f.id)
          : filter === "all" ||
            (filter === "system" && isSystem(f)) ||
            (filter === "reg" && isRegistry(f)) ||
            (filter === "files" && !isRegistry(f) && !isSystem(f))
      if (!matches || !needle) return matches
      const path = isSystem(f) ? term(f.path) : f.path
      return normalize(path + " " + term(f.note) + " " + term(f.category)).includes(needle)
    })
  }, [items, filter, query, actionable, term])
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
          <small className="ellipsis">{term(findingCaption(f))}</small>
        )}
      </div>
      <Btn
        title={t("Copier le chemin", "Copy path")}
        icon={Copy}
        style="flat"
        action={() => copy(f.path)}
      />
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
  const warning = incomplete.length
    ? [t("Vérification partielle", "Partial check"), ...incomplete.map(term)].join(" · ")
    : ""
  if (!items.length)
    return (
      <Empty icon={warning ? TriangleAlert : saved ? Archive : Check}>
        {saved
          ? t("Quarantaine vide", "Quarantine is empty")
          : appScan
            ? t("Aucun résidu trouvé", "No leftovers found")
            : t("Aucune correspondance", "No matches")}
        {warning && <small>{warning}</small>}
        {!saved && deepScan && (
          <Btn
            icon={Search}
            label={t("Recherche approfondie", "Deep scan")}
            style="primary"
            action={deepScan}
          />
        )}
      </Empty>
    )
  return (
    <>
      <div className="row filters findingBar">
        <SearchBox
          hint={t("Filtrer par chemin", "Filter by path")}
          term={query}
          set={(s) => {
            search(s)
            clearSelection()
          }}
        />
        <i />
        {(hasKeys || hasMix || (hasSystem && hasFiles)) && (
          <div className="seg">
            {[
              ["all", t("Tout", "All")],
              ...(hasFiles && (hasSystem || hasKeys)
                ? [["files", t("Fichiers", "Files")]]
                : []),
              ...(hasKeys ? [["reg", term("Registre")]] : []),
              ...(hasSystem ? [["system", t("Système", "System")]] : []),
              ...(hasMix ? [["available", t("Déplaçables", "Available")]] : []),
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
              label={t("Sélectionner les éléments disponibles", "Select available items")}
              checked={all}
              set={() => mark(all ? [] : eligible.map((f) => f.id))}
            />
          )}
          <span>
            {number(visible.length)} {t("élément", "item")}
            {visible.length === 1 ? "" : "s"}
          </span>
          <i />
          {bytes(visible) > 0 && (
            <span>
              {visible.some((f) => !isReference(f) && f.partial) ? "≥ " : ""}
              {size(bytes(visible))}
              {saved ? t(" sur le disque", " on disk") : ""}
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
              {t("Aucun résultat", "No results")}
              <Btn
                label={t("Réinitialiser", "Reset")}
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
              ? (f.restoreOnly ? t("Restauration uniquement · ", "Restore only · ") : "") +
                (f.date && date(f.date)) +
                " · " +
                f.path
              : off
                ? t("Exclu", "Excluded")
                : term(findingCaption(f))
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
                    label={t("Sélectionner ", "Select ") + f.path}
                    set={() => mark(toggle(marks, f.id))}
                  />
                ) : (
                  <ReadOnly note={off ? t("Exclu", "Excluded") : f.note} />
                )}
                <Icon />
                <div
                  className="flex"
                  title={!caption && f.note ? f.path + "\n" + term(f.note) : f.path}
                >
                  <b className="ellipsis">{saved ? f.name : f.path}</b>
                  {caption && (
                    <small className="ellipsis" title={term(f.note) || undefined}>
                      {caption}
                    </small>
                  )}
                </div>
                {!reg && (
                  <span className="muted">
                    {f.partial ? "≥ " : ""}
                    {size(f.bytes)}
                  </span>
                )}
                <div className="row fileActions">
                  {!saved && f.movable && (
                    <Btn
                      title={
                        off
                          ? exact
                            ? t("Retirer l’exclusion", "Remove exclusion")
                            : t("Gérer les exclusions", "Manage exclusions")
                          : t("Exclure ce chemin", "Exclude this path")
                      }
                      icon={off ? Undo2 : EyeOff}
                      style="flat"
                      action={off && !exact ? manage : () => ignore(f)}
                    />
                  )}
                  <Btn
                    title={t("Copier le chemin", "Copy path")}
                    icon={Copy}
                    style="flat"
                    action={() => copy(f.path)}
                  />
                  {!saved && (
                    <Btn
                      title={
                        reg
                          ? t("Sauvegarder la clé en .reg", "Back up key as .reg")
                          : t("Afficher dans l’Explorateur", "Show in File Explorer")
                      }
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
                <b>{term(f.path)}</b>
                <small>{term(findingCaption({ ...f, partial: false }))}</small>
              </div>
            </div>
          ))}
          {shared.length > 6 ? (
            <details open={only === "reg" || !!query || !entries.length}>
              <summary style={{ paddingInline: 17 }}>
                {t("Références du registre", "Registry references")} ({number(shared.length)})
              </summary>
              {associations}
            </details>
          ) : (
            associations
          )}
        </div>
      </div>
      <div className="row status actions">
        {!saved && appScan && !actionable.size && (
          <span>{t("Résultats en lecture seule", "Read-only results")}</span>
        )}
        {chosen.length > 0 && (
          <span>
            {number(chosen.length)}{" "}
            {t(chosen.length > 1 ? "sélectionnés" : "sélectionné", "selected")}
            {bytes(chosen) > 0 ? " · " + size(bytes(chosen)) : ""}
          </span>
        )}
        <i />
        {!saved && deepScan && !actionable.size && (
          <Btn
            icon={Search}
            label={t("Recherche approfondie", "Deep scan")}
            action={deepScan}
          />
        )}
        {saved && (
          <Btn
            icon={Trash2}
            label={t("Corbeille", "Recycle Bin")}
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
        {!preview && (
          <Btn
            icon={saved ? RotateCcw : Archive}
            label={
              saved
                ? t("Restaurer", "Restore")
                : t("Mettre en quarantaine", "Move to quarantine")
            }
            style="primary"
            disabled={!chosen.length}
            action={() => change(saved, chosen, false)}
          />
        )}
      </div>
    </>
  )
}
