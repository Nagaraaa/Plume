import type { useI18n } from "./i18n"
import type { Finding } from "./model"

// A source can be incomplete even when it returned no rows. Conversely a
// folder may be unreadable without any system source having failed.
export function scanWarning(
  incomplete: readonly string[],
  hits: readonly Pick<Finding, "category" | "partial">[],
  { t, term }: ReturnType<typeof useI18n>,
) {
  const sources = new Set(incomplete)
  for (const f of hits) {
    if (!f.partial) continue
    if (f.category === "Valeur de registre") sources.add("Compatibilité Windows")
    else if (f.category !== "Référence système") sources.add("Dossiers")
    else if (!incomplete.some((s) => s === "Tâches planifiées" || s === "Services et pilotes"))
      sources.add(t("Références système", "System references"))
  }
  if (!sources.size) return ""
  if (sources.size === 1) {
    if (sources.has("Tâches planifiées"))
      return t("Plume n’a pas pu vérifier toutes les tâches planifiées.", "Plume couldn’t check all scheduled tasks.")
    if (sources.has("Services et pilotes"))
      return t("Plume n’a pas pu vérifier tous les services et pilotes.", "Plume couldn’t check all services and drivers.")
    if (sources.has("Compatibilité Windows"))
      return t("Plume n’a pas pu vérifier tous les réglages de compatibilité Windows.", "Some Windows compatibility settings couldn’t be checked.")
    if (sources.has("Dossiers"))
      return t("Plume n’a pas pu lire tous les dossiers.", "Plume couldn’t read all folders.")
  }
  const labels = Array.from(sources, (s) => s === "Dossiers" ? t("Dossiers", "Folders") : term(s))
  return [t("Vérification incomplète", "Incomplete check"), ...labels].join(" · ")
}
