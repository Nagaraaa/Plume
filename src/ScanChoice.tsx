import { Check, ChevronRight, FolderSearch, ScanSearch } from "lucide-react"
import { Btn, Dialog } from "./components"
import { useI18n } from "./i18n"
import type { SearchTarget } from "./removals"

export function ScanChoice({
  target,
  start,
  close,
  error,
}: {
  target: SearchTarget
  start: (mode: "standard" | "deep") => void
  close: () => void
  error: string
}) {
  const { t } = useI18n()
  const store = target.removal?.app.kind === "Store"
  return (
    <Dialog
      title={
        target.completed
          ? t("Désinstallation terminée", "Uninstall complete")
          : t("Rechercher les résidus", "Scan for leftovers")
      }
      close={close}
    >
      <div className="scanChoice">
        <div className="row scanTarget">
          {target.completed && <Check />}
          <b className="ellipsis" title={target.name}>
            {target.name}
          </b>
        </div>
        {!target.removal && (
          <p>
            {t(
              "Recherche par nom. Vérifiez les chemins avant de déplacer des fichiers.",
              "Searching by name. Check the paths before moving files.",
            )}
          </p>
        )}
        {(["standard", "deep"] as const).map((mode) => {
          const standard = mode === "standard"
          const name = standard
            ? t("Recherche ciblée", "Targeted scan")
            : t("Recherche approfondie", "Deep scan")
          const description = standard
            ? t("Dossiers de l’application et registre", "App folders and registry")
            : store
              ? t("Inclut les dossiers de noms proches", "Includes similarly named folders")
              : target.removal
                ? t(
                    "Inclut les raccourcis et les références système",
                    "Includes shortcuts and system references",
                  )
                : t(
                    "Inclut les noms proches et les raccourcis",
                    "Includes similar names and shortcuts",
                  )
          return (
            <button
              type="button"
              className="row scanOption"
              key={mode}
              onClick={() => start(mode)}
            >
              {standard ? <FolderSearch /> : <ScanSearch />}
              <span className="flex">
                <b>{name}</b>
                <small>{description}</small>
              </span>
              <ChevronRight />
            </button>
          )
        })}
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="row footer">
        <i />
        <Btn
          label={target.completed ? t("Plus tard", "Later") : t("Annuler", "Cancel")}
          action={close}
        />
      </div>
    </Dialog>
  )
}
