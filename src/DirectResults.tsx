import {
  Check,
  Database,
  File,
  Folder,
  Minus,
  RotateCcw,
  ScanLine,
  Shield,
  X,
  TriangleAlert,
} from "lucide-react"
import { Btn, Empty, toggle } from "./components"
import { KeptSummary } from "./KeptSummary"
import { lockedReason } from "./findingReason"
import { type directGroups, historyValue, isMachineItem, isSharedValue } from "./findingSelection"
import { useI18n } from "./i18n"
import { scanWarning } from "./scanWarning"
import type { Finding } from "./model"
import "./directResults.css"

type Props = {
  report: {
    hits: Finding[]
    error?: string
    incomplete?: string[]
    denied?: string[]
    quarantined?: number
    recycled?: number
  }
  groups: ReturnType<typeof directGroups>
  deep: boolean
  ignored: string[]
  marks: string[]
  mark: (ids: string[]) => void
  move: (rows: Finding[]) => void
  retry: () => void
  advanced?: () => void
  finish: () => void
  restore: () => void
}

const isKey = (item: Finding) => item.category === "Registre" || isSharedValue(item)

export function DirectResults({
  report,
  groups,
  deep,
  ignored,
  marks,
  mark,
  move,
  retry,
  advanced,
  finish,
  restore,
}: Props) {
  const locale = useI18n()
  const { t, term, size, number } = locale
  const { hits, error, incomplete = [], denied = [], quarantined = 0, recycled = 0 } = report
  const { regular, individual, locked } = groups
  const eligible = [...regular, ...individual]
  const files = eligible.filter((item) => !isKey(item))
  const keys = eligible.filter(isKey)
  const selected = new Set(marks)
  const chosen = eligible.filter((item) => selected.has(item.id))
  const bulk = new Set(regular.map((item) => item.id))
  const checked = regular.filter((item) => selected.has(item.id)).length
  const all = checked === regular.length
  const removed = quarantined + recycled
  const moved =
    removed === 1
      ? t("1 élément supprimé", "1 item removed")
      : t(number(removed) + " éléments supprimés", number(removed) + " items removed")
  const warning = scanWarning(incomplete, hits, locale)

  // Select all affects only verified items. Preserve any choices made one by one.
  function toggleAll() {
    const next = individual.filter((item) => selected.has(item.id)).map((item) => item.id)
    mark(all ? next : [...bulk, ...next])
  }

  function row(item: Finding, frozen = false) {
    const kind = frozen ? "locked" : bulk.has(item.id) ? "regular" : "individual"
    const Icon = isKey(item)
      ? Database
      : ["Dossier", "Installation", "Emplacement"].includes(item.category)
        ? Folder
        : File
    const kept = denied.includes(item.id)
    const active = !frozen && selected.has(item.id)
    const detail = frozen
      ? lockedReason(item, { ignored }, locale)
      : kept
        ? t("Autorisation non accordée", "Permission not granted")
        : historyValue(item)
          ? [term(item.note), item.name].filter(Boolean).join(" · ")
          : isMachineItem(item) || item.digest?.startsWith("profile-v1:") ||
            item.digest?.startsWith("hkcu-alias-v1:") ||
            item.note === "Réglages du cache"
          ? term(item.note)
          : item.systemBin
            ? t("Autorisation Windows possible", "Windows may ask for permission")
            : kind === "individual" && ["Dossier", "Registre", "Réglages"].includes(item.category)
              ? t("Peut contenir des réglages personnels", "May contain personal settings")
              : ""
    const content = (
      <>
        <Icon aria-hidden="true" />
        <span className="flex">
          <span className="directPath">{item.path}</span>
          {detail && <small className="findingReason">{detail}</small>}
        </span>
        {!isKey(item) && item.bytes > 0 && (
          <span className="muted">
            {item.partial && "≥ "}
            {size(item.bytes)}
          </span>
        )}
      </>
    )
    return (
      <div key={item.id} className="directRow row" data-kind={kind} data-checked={active}>
        {frozen ? (
          <div className="directItem row">{content}</div>
        ) : (
          <button
            type="button"
            role="checkbox"
            className="directItem row"
            aria-label={item.path}
            aria-description={detail || undefined}
            aria-checked={active}
            onClick={() => mark(toggle(marks, item.id))}
          >
            <span className="check" aria-hidden="true">
              {active && <Check />}
            </span>
            {content}
          </button>
        )}
        {kind === "individual" && item.systemBin && !chosen.length && (
          <Btn
            icon={Shield}
            label={
              kept ? t("Réessayer", "Retry") : t("Retirer avec Windows", "Remove with Windows")
            }
            action={() => move([item])}
          />
        )}
      </div>
    )
  }

  function group(title: string, rows: Finding[]) {
    return (
      rows.length > 0 && (
        <section className="directGroup">
          <h2>
            {title} <span aria-hidden="true">({number(rows.length)})</span>
          </h2>
          {rows.map((item) => row(item))}
        </section>
      )
    )
  }

  return (
    <section className="directResults">
      {!error && hits.length > 0 && (
        <div className="directTools row">
          {regular.length > 0 && (
            <button
              type="button"
              role="checkbox"
              className="selectVisible"
              aria-checked={all || (checked ? "mixed" : false)}
              title={t("Éléments vérifiés uniquement", "Verified items only")}
              onClick={toggleAll}
            >
              <span className="check" aria-hidden="true">
                {all ? <Check /> : checked ? <Minus /> : null}
              </span>
              {all
                ? t("Désélectionner les caches", "Deselect caches")
                : t("Sélectionner les caches", "Select caches")}
              <span aria-hidden="true">({number(regular.length)})</span>
            </button>
          )}
          <i />
          <span className="muted">
            {deep ? t("Avancé", "Advanced") : t("Normal", "Normal")}
          </span>
        </div>
      )}
      <div className="directList scroll">
        {error ? (
          <Empty icon={TriangleAlert}>
            <span role="alert">{term(error)}</span>
            <Btn label={t("Réessayer", "Retry")} action={retry} />
          </Empty>
        ) : !hits.length ? (
          <Empty icon={warning ? TriangleAlert : advanced ? ScanLine : Check}>
            <span role="status">
              {removed ? moved : warning || (deep
                ? t("Aucun résidu trouvé", "No leftovers found")
                : t("Aucun résidu trouvé en mode Normal", "No leftovers found in Normal mode"))}
            </span>
            {removed > 0 && warning && <span>{warning}</span>}
          </Empty>
        ) : (
          <>
            {removed > 0 && (
              <div role="status" className="directDone row">
                <Check />
                {moved}
              </div>
            )}
            {warning && (
              <div role="alert" className="row">
                <TriangleAlert />
                {warning}
              </div>
            )}
            {group(t("Fichiers et dossiers", "Files and folders"), files)}
            {group(t("Registre", "Registry"), keys)}
            {locked.length > 0 && (
              <details className="directLocked keptItems" open={!eligible.length}>
                <KeptSummary count={locked.length} />
                {locked.map((item) => row(item, true))}
              </details>
            )}
          </>
        )}
      </div>
      <div className="directBar row">
        {quarantined > 0 && (
          <button type="button" className="link" onClick={restore}>
            <RotateCcw />
            {t("Restaurer", "Restore")}
          </button>
        )}
        <i />
        {!error && chosen.length > 0 && (
          <div className="row">
            <span role="status" className="muted">
              {number(chosen.length)}{" "}
              {t(chosen.length > 1 ? "sélectionnés" : "sélectionné", "selected")}
            </span>
            <Btn title={t("Effacer la sélection", "Clear selection")} icon={X}
              style="flat tiny" action={() => mark([])} />
          </div>
        )}
        <Btn
          label={t("Terminer", "Finish")}
          style={advanced || (!error && eligible.length) ? "" : "primary"}
          action={finish}
        />
        {advanced && (
          <Btn
            style="primary"
            label={t("Scanner en mode avancé", "Run advanced scan")}
            action={advanced}
          />
        )}
        {!error && eligible.length > 0 && (
          <Btn
            style="primary"
            label={t("Supprimer la sélection", "Remove selected")}
            disabled={!chosen.length}
            action={() => move(chosen)}
          />
        )}
      </div>
    </section>
  )
}
