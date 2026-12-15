import { useEffect, useRef, useState } from "react"
import { Check, RefreshCw, LoaderCircle, TriangleAlert } from "lucide-react"
import { Btn, Dialog } from "./components"
import { useI18n } from "./i18n"
import type { SearchTarget } from "./removals"

export function ScanChoice({
  target,
  start,
  recheck,
  checking,
  stillListed,
  close,
  error,
}: {
  target: SearchTarget
  start: (mode: "standard" | "deep") => void
  recheck: (automatic?: boolean) => Promise<void>
  checking: boolean
  stillListed: boolean
  close: () => void
  error: string
}) {
  const { t } = useI18n()
  const [mode, setMode] = useState<"standard" | "deep">("standard")
  const store = (target.preview || target.removal?.app)?.kind === "Store"
  const probe = useRef(recheck)
  probe.current = recheck
  // Only watch a live attempt while the choice is on screen. Schedule the
  // next check after the last reply so slow assistants cannot pile up calls.
  const watching = !!target.pending && !!target.preview && !error
  useEffect(() => {
    if (!watching) return
    let stopped = false
    let attempts = 0
    let timer: ReturnType<typeof setTimeout>
    const poll = async () => {
      await probe.current(true)
      if (!stopped) timer = setTimeout(poll, ++attempts < 16 ? 3500 : 12000)
    }
    timer = setTimeout(poll, 3000)
    return () => {
      stopped = true
      clearTimeout(timer)
    }
  }, [watching, target.pending])
  return (
    <Dialog
      title={
        target.preview
          ? t("Désinstallation non confirmée", "Uninstall not confirmed")
          : t("Rechercher les résidus", "Scan for leftovers")
      }
      close={() => {
        if (!checking) close()
      }}
      lock={checking}
    >
      <div className="scanChoice">
        <div className="row scanTarget">
          {target.completed && <Check />}
          {watching ? (
            <LoaderCircle className="spin" />
          ) : (
            target.preview && <TriangleAlert className="pendingIcon" />
          )}
          <b className="ellipsis" title={target.name}>
            {target.name}
          </b>
          {target.completed && (
            <span className="scanDone">
              {t("Désinstallation terminée", "Uninstall complete")}
            </span>
          )}
        </div>
        {target.preview ? (
          <p>
            {stillListed
              ? t(
                  "Windows la répertorie toujours. Aucun élément ne pourra être supprimé.",
                  "Windows still lists this app. Removal is unavailable.",
                )
              : watching
                ? t(
                    "Vérification en cours. La suppression reste bloquée.",
                    "Checking the uninstall. Removal is unavailable for now.",
                  )
                : t(
                    "La suppression reste bloquée tant que Windows liste l’application.",
                    "Removal is unavailable while Windows still lists this app.",
                  )}
          </p>
        ) : (
          !target.removal && (
            <p>
              {t(
                "Recherche par nom. Le nom seul ne suffit pas pour autoriser une suppression.",
                "A name match alone cannot authorize removal.",
              )}
            </p>
          )
        )}
        <div role="radiogroup" aria-label={t("Mode de recherche", "Scan mode")}>
          {(["standard", "deep"] as const).map((value) => {
            const normal = value === "standard"
            const name = normal ? t("Normal", "Normal") : t("Avancé", "Advanced")
            const description = normal
              ? t(
                  "Vérifie les dossiers habituels et le registre.",
                  "Checks common folders and registry keys.",
                )
              : store
                ? t(
                    "Recherche aussi les dossiers aux noms proches.",
                    "Also checks for similarly named folders.",
                  )
                : t(
                    "Examine plus de raccourcis et les traces système.",
                    "Checks more shortcuts and system entries.",
                  )
            return (
              <label className="row scanOption" key={value}>
                <input
                  type="radio"
                  name="scanMode"
                  value={value}
                  aria-label={name}
                  aria-describedby={"description-" + value}
                  checked={mode === value}
                  disabled={checking}
                  onChange={() => setMode(value)}
                />
                <span className="flex">
                  <b>{name}</b>
                  {normal && (
                    <span className="scanRecommended">{t("Recommandé", "Recommended")}</span>
                  )}
                  <small id={"description-" + value}>{description}</small>
                </span>
              </label>
            )
          })}
        </div>
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="row footer">
        <i />
        <Btn
          label={
            target.completed || target.preview
              ? t("Plus tard", "Later")
              : t("Annuler", "Cancel")
          }
          disabled={checking}
          action={close}
        />
        {target.preview && target.pending && (
          <Btn
            icon={RefreshCw}
            label={t("Vérifier à nouveau", "Check again")}
            disabled={checking}
            action={() => void recheck()}
          />
        )}
        <Btn
          label={t("Scanner", "Scan")}
          style="primary"
          disabled={checking}
          action={() => start(mode)}
        />
      </div>
    </Dialog>
  )
}
