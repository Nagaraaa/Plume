import { ChevronDown, LockKeyhole } from "lucide-react"
import { keptLabel } from "./findingReason"
import { useI18n } from "./i18n"
import "./keptSummary.css"

export function KeptSummary({ count }: { count: number }) {
  const locale = useI18n()
  const { t } = locale
  return (
    <summary>
      <LockKeyhole aria-hidden="true" />
      <span className="keptNotice">
        <b>{keptLabel(count, locale)}</b>
        <span>
          {count === 1
            ? t(
                "Rien à faire ici. Ne le supprimez pas manuellement.",
                "Nothing to do here. Do not delete this item manually.",
              )
            : t(
                "Rien à faire ici. Ne les supprimez pas manuellement.",
                "Nothing to do here. Do not delete these items manually.",
              )}
        </span>
      </span>
      <span className="keptToggle">
        <span className="keptMore">{t("Voir pourquoi", "See why")}</span>
        <span className="keptLess">{t("Masquer", "Hide reasons")}</span>
        <ChevronDown aria-hidden="true" />
      </span>
    </summary>
  )
}
