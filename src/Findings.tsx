import { useState, useMemo, useRef, type ReactNode } from "react"
import { invoke } from "@tauri-apps/api/core"
import {
  Archive,
  Trash2,
  Check,
  Undo2,
  ShieldCheck,
  Minus,
  X,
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
import { scanWarning } from "./scanWarning"
import { Finding, normalize, overlapsExclusion, findingCaption } from "./model"
import {
  availableItems,
  canPurge,
  findingSelection,
  individualItem,
  historyValue,
  isSharedValue,
  isSystem,
  isReference,
  needsReview,
} from "./findingSelection"
import { KeptSummary } from "./KeptSummary"
import { useFindingMenu } from "./FindingMenu"
import "./findings.css"

const isRegistry = (f: Finding) => f.category === "Registre" || isSharedValue(f)
const bytes = (arr: Finding[]) => arr.reduce((v, f) => v + f.bytes, 0)

function ReadOnly({ note }: { note: string }) {
  const { t, term } = useI18n()
  const label = t("Conservé", "Kept")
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
  nameOnly?: boolean
  denied?: string[]
  deepScan?: () => void
  incomplete?: string[]
  saved: boolean
  items: Finding[]
  ignored: string[]
  exclude: (x: string[]) => void
  marks: string[]
  mark: (x: string[]) => void
  copy: (s: string) => void
  change: (restore: boolean, items: Finding[], purge: boolean) => void
  notify: (s: string) => void
  exportMenu: (ids: string[]) => ReactNode
  manage: () => void
}
export function Findings({
  appScan,
  preview,
  nameOnly,
  denied = [],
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
  const locale = useI18n()
  const { t, term, size, date, number } = locale
  const [query, search] = useState(""),
    [only, setOnly] = useState("all")
  const anchor = useRef<string | undefined>(undefined)
  const available = useMemo(
    () => availableItems(items, ignored, saved, preview || nameOnly),
    [items, ignored, saved, preview, nameOnly],
  )
  const actionable = useMemo(() => new Set(available.map((f) => f.id)), [available])
  const hasMix = !saved && actionable.size > 0 && actionable.size < items.length
  const filter = only === "available" && !hasMix ? "all" : only
  const { eligible, protectedRows, shared, system } = useMemo(() => {
    const needle = normalize(query.trim())
    const eligible: Finding[] = [],
      protectedRows: Finding[] = [],
      shared: Finding[] = [],
      system: Finding[] = []
    for (const f of items) {
      const matches =
        filter === "available"
          ? actionable.has(f.id)
          : filter === "all" ||
            (filter === "system" && isSystem(f)) ||
            (filter === "reg" && isRegistry(f)) ||
            (filter === "files" && !isRegistry(f) && !isSystem(f))
      if (!matches) continue
      if (needle) {
        const path = isSystem(f) ? term(f.path) : f.path
        if (!normalize(path + " " + term(f.note) + " " + term(f.category)).includes(needle))
          continue
      }
      if (actionable.has(f.id)) eligible.push(f)
      else if (isSharedValue(f)) shared.push(f)
      else if (isSystem(f)) system.push(f)
      else protectedRows.push(f)
    }
    return { eligible, protectedRows, shared, system }
  }, [items, filter, query, actionable, term])
  const selection = findingSelection(available, eligible, marks, saved)
  const { chosen, regular, individual, reviewed, hidden, canAct, all, mixed } =
    selection
  const visible = [
    ...regular,
    ...individual,
    ...reviewed,
    ...protectedRows,
    ...system,
    ...shared,
  ]
  const usesBin = !saved && (chosen.length ? chosen : eligible).some((f) => f.systemBin)
  const selected = new Set(chosen.map((f) => f.id))
  const visibleBytes = bytes(visible)
  const chosenBytes = bytes(chosen)
  const protectedCount = visible.length - eligible.length
  const hasKeys = items.some(isRegistry)
  const hasSystem = items.some(isSystem)
  const hasFiles = items.some((f) => !isRegistry(f) && !isSystem(f))
  function showAll() {
    anchor.current = undefined
    search("")
    setOnly("all")
  }
  function explicit(item: Finding) {
    return needsReview(item) || (saved ? !!item.unverified : individualItem(item))
  }
  function select(item: Finding, range: boolean) {
    if (range && explicit(item)) return
    mark(selection.toggleRow(item.id, range ? (anchor.current ?? null) : undefined))
    if (explicit(item)) anchor.current = undefined
    else if (!range || !regular.some((f) => f.id === anchor.current)) anchor.current = item.id
  }
  function toggleVisible() {
    anchor.current = undefined
    mark(selection.toggleVisible())
  }
  function ignore(f: Finding) {
    const next = toggle(ignored, f.path.toLowerCase())
    exclude(next)
    mark(chosen.filter((row) => !overlapsExclusion(row.path, next)).map((row) => row.id))
    anchor.current = undefined
  }
  async function action(f: Finding) {
    try {
      if (f.category === "Registre") notify(await invoke<string>("backup_key", { id: f.id }))
      else await invoke("reveal", { id: f.id })
    } catch (e) {
      notify(String(e))
    }
  }
  const menu = useFindingMenu({
    visible,
    actionable,
    saved,
    preview,
    nameOnly,
    denied,
    ignored,
    copy,
    apply: (item) => change(saved, [item], false),
  })
  function entry(f: Finding) {
    const can = actionable.has(f.id)
    const checked = selected.has(f.id)
    const sharedValue = isSharedValue(f)
    const reg = f.category === "Registre"
    const off = !saved && !sharedValue && overlapsExclusion(f.path, ignored)
    const exact = off && ignored.includes(f.path.toLowerCase())
    const kept = can && denied.includes(f.id)
    const orphan = saved && f.category === "Récupération"
    const caption = orphan ? t("Restauration impossible. Contenu conservé.", "Cannot restore. Contents kept.") : saved
      ? [
          f.unverified && t("Ancienne sauvegarde non vérifiable", "Unverified older backup"),
          !f.unverified && f.restoreOnly && t("Restauration uniquement", "Restore only"),
          f.date && date(f.date),
          f.path,
        ]
          .filter(Boolean)
          .join(" · ")
      : !can
        ? menu.reason(f)
        : kept
          ? t("Retrait interrompu · conservé", "Removal interrupted · kept")
          : term(findingCaption(f))
    const Icon =
      reg || sharedValue
        ? Database
        : f.category === "Cache web"
          ? Globe
          : ["Temporaire", "Copie du désinstalleur", "Réglages"].includes(f.category)
            ? FileText
            : f.category.startsWith("Récents") || f.category === "Raccourci"
              ? FileSymlink
              : FolderOpen
    return (
      <div
        key={f.id}
        className={[
          "item file",
          can ? "selectable" : "protected",
          can && needsReview(f) && "reviewed",
          checked && "checked",
          off && "ignored",
          sharedValue && "association",
        ]
          .filter(Boolean)
          .join(" ")}
        onClick={(event) => {
          if (!can || (event.target as Element).closest("button")) return
          event.currentTarget
            .querySelector<HTMLButtonElement>(".check")
            ?.focus({ preventScroll: true })
          select(f, event.shiftKey)
        }}
        onContextMenu={(event) => orphan ? event.preventDefault() : menu.context(f, event)}
        onKeyDown={(event) => {
          if (
            !orphan && event.ctrlKey &&
            event.key.toLowerCase() === "c" &&
            window.getSelection()?.isCollapsed
          ) {
            event.preventDefault()
            copy(f.path)
          }
        }}
      >
        {can ? (
          <CheckBox
            checked={checked}
            label={
              t("Sélectionner ", "Select ") +
              f.path +
              (explicit(f) && caption ? " · " + caption : "")
            }
            set={(shift) => select(f, shift)}
          />
        ) : (
          <ReadOnly note={caption} />
        )}
        <Icon aria-hidden="true" />
        <div
          className="flex"
          title={orphan ? undefined : !caption && f.note ? f.path + "\n" + term(f.note) : f.path}
        >
          <b className="ellipsis">{orphan ? t("Sauvegarde incomplète", "Incomplete backup") : saved ? f.name : f.path}</b>
          {caption && (
            <small
              className={can ? "ellipsis" : "findingReason"}
              role={kept ? "status" : undefined}
              title={can ? term(f.note) || caption : undefined}
            >
              {caption}
            </small>
          )}
        </div>
        {!orphan && !reg && !sharedValue && (
          <span className="muted findingSize">
            {f.partial ? "≥ " : ""}
            {size(f.bytes)}
          </span>
        )}
        {saved && menu.action(f)}
        <div className="row fileActions">
          {!saved && !preview && !nameOnly && !sharedValue && f.movable && (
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
          {!saved && !sharedValue && !historyValue(f) && (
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
          {!orphan && menu.trigger(f)}
        </div>
      </div>
    )
  }
  const warning = saved ? "" : scanWarning(incomplete, items, locale)
  if (!items.length)
    return (
      <Empty icon={warning ? TriangleAlert : saved ? Archive : Check}>
        {saved
          ? t("Aucun élément à restaurer", "Nothing to restore")
          : warning || (appScan
            ? t("Aucun résidu trouvé", "No leftovers found")
            : t("Aucune correspondance", "No matches"))}
        {!saved && deepScan && (
          <Btn
            icon={Search}
            label={t("Scanner en mode avancé", "Run advanced scan")}
            style="primary"
            action={deepScan}
          />
        )}
      </Empty>
    )
  return (
    <>
      {saved && items.some(historyValue) && <div role="note">{t(
        "Restaurez les historiques avant de réinstaller l’application.",
        "Restore history entries before reinstalling the app.",
      )}</div>}
      <div className="row filters findingBar">
        <SearchBox
          hint={t("Filtrer par chemin", "Filter by path")}
          term={query}
          set={(s) => {
            search(s)
            anchor.current = undefined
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
                  anchor.current = undefined
                }}
              >
                {title}
              </button>
            ))}
          </div>
        )}
        {exportMenu(visible.map((f) => f.id))}
      </div>
      <div
        className="results findingResults"
        onKeyDown={(e) => {
          if (eligible.length && e.ctrlKey && e.key.toLowerCase() === "a") {
            e.preventDefault()
            if (regular.length && !all) toggleVisible()
          }
        }}
      >
        <div className="summary row">
          {regular.length > 0 && (
            <button
              type="button"
              className="selectVisible"
              role="checkbox"
              aria-checked={mixed ? "mixed" : all}
              aria-keyshortcuts="Control+A"
              aria-description={
                individual.length
                  ? t("Hors choix individuels", "Excludes items requiring individual selection")
                  : reviewed.length
                    ? t("Hors éléments à vérifier", "Excludes items needing review")
                    : t("Éléments disponibles affichés", "Available items in view")
              }
              onClick={toggleVisible}
            >
              <span className="check" aria-hidden="true">
                {all ? <Check /> : mixed ? <Minus /> : null}
              </span>
              {appScan && !saved
                ? all
                  ? t("Désélectionner les caches", "Deselect caches")
                  : t("Sélectionner les caches", "Select caches")
                : all ? t("Tout désélectionner", "Deselect all") : t("Tout sélectionner", "Select all")}
              <span>({number(regular.length)})</span>
            </button>
          )}
          <i />
          <span>
            {number(visible.length)} {t("élément", "item")}
            {visible.length === 1 ? "" : "s"}
            {visibleBytes > 0 && (
              <>
                {" · "}
                {visible.some((f) => !isReference(f) && f.partial) ? "≥ " : ""}
                {size(visibleBytes)}
                {saved ? t(" sur le disque", " on disk") : ""}
              </>
            )}
          </span>
        </div>
        {warning && (
          <div className="watchLimit row" role="status">
            <TriangleAlert />
            {warning}
          </div>
        )}
        <div className="scroll" key={filter + "\n" + query} onScroll={menu.close}>
          {!visible.length && (
            <Empty icon={Search}>
              {t("Aucun résultat", "No results")}
              <Btn label={t("Réinitialiser", "Reset")} action={showAll} />
            </Empty>
          )}
          {regular.map(entry)}
          {individual.map(entry)}
          {reviewed.length > 0 && (
            <section className="reviewedGroup" aria-label={term("À vérifier")}>
              <div className="reviewedHeading row">
                <TriangleAlert aria-hidden="true" />
                <span>
                  {term("À vérifier")} ({number(reviewed.length)})
                </span>
              </div>
              {reviewed.map(entry)}
            </section>
          )}
          {saved && protectedRows.map(entry)}
          {!saved && protectedCount > 0 && (
            <details className="keptItems" open={!eligible.length}>
              <KeptSummary count={protectedCount} />
              {protectedRows.map(entry)}
              {system.map((f) => (
                <div key={f.id} className="item file protected">
                  <ReadOnly note={menu.reason(f)} />
                  <Cpu aria-hidden="true" />
                  <div className="flex">
                    <b>{term(f.path)}</b>
                    <small className="findingReason">
                      {[term(findingCaption({ ...f, partial: false })), menu.reason(f)]
                        .filter(Boolean)
                        .join(" · ")}
                    </small>
                  </div>
                </div>
              ))}
              {shared.map(entry)}
            </details>
          )}
        </div>
      </div>
      <div className="row status actions findingFooter">
        {!saved && appScan && !actionable.size && (
          <span>{t("Tous les éléments restent en place", "All items will stay in place")}</span>
        )}
        {chosen.length > 0 && (
          <div className="row selectionCount">
            <span aria-live="polite">
              {number(chosen.length)}{" "}
              {t(chosen.length > 1 ? "sélectionnés" : "sélectionné", "selected")}
              {chosenBytes > 0 && <span className="selectionSize"> · {size(chosenBytes)}</span>}
            </span>
            <Btn
              title={t("Effacer la sélection", "Clear selection")}
              icon={X}
              style="flat tiny"
              action={() => {
                anchor.current = undefined
                mark([])
              }}
            />
          </div>
        )}
        {hidden > 0 && (
          <button type="button" className="hiddenSelection" onClick={showAll}>
            <TriangleAlert aria-hidden="true" />
            {number(hidden)}{" "}
            {t(
              hidden > 1 ? "masqués · Afficher tout" : "masqué · Afficher tout",
              "hidden · Show all",
            )}
          </button>
        )}
        {saved && !chosen.length && bytes(items) > 0 && (
          <span>{size(bytes(items))} {t("en quarantaine", "in quarantine")}</span>
        )}
        <i />
        {!saved && deepScan && !actionable.size && (
          <Btn
            icon={Search}
            label={t("Scanner en mode avancé", "Run advanced scan")}
            style="primary"
            action={deepScan}
          />
        )}
        {saved && (
          <Btn
            icon={Trash2}
            label={t("Supprimer définitivement", "Delete permanently")}
            disabled={!canAct || !canPurge(chosen)}
            action={() => change(true, chosen, true)}
          />
        )}
        {!preview && (saved || actionable.size > 0) && (
          <Btn
            icon={saved ? RotateCcw : appScan || usesBin ? Trash2 : Archive}
            label={
              saved
                ? t("Restaurer", "Restore")
                : appScan || usesBin
                  ? t("Supprimer la sélection", "Remove selected")
                  : t("Mettre en quarantaine", "Move to quarantine")
            }
            style="primary"
            disabled={!canAct}
            action={() => change(saved, chosen, false)}
          />
        )}
      </div>
      {menu.popup}
    </>
  )
}
