import { useEffect, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { Check, Download, ExternalLink, LoaderCircle, RefreshCw } from "lucide-react"
import { Btn, Dialog, Switch } from "./components"
import { useI18n, type Translator } from "./i18n"
import releases from "./releases.json"
import { highlights, isUpgrade, type ReleaseNote } from "./updateModel"
import "./updates.css"

export const version = releases[0].version
type Offer = ReleaseNote & { preview: boolean; size: number; previous?: ReleaseNote[] }
type Status = "idle" | "checking" | "current" | "available" | "installing" | "error"

function message(t: Translator, reason: string) {
  switch (reason) {
    case "signature":
      return t("Signature de mise à jour invalide.", "Invalid update signature.")
    case "integrity":
      return t(
        "Le fichier téléchargé ne correspond pas à la version annoncée.",
        "The download doesn’t match the release.",
      )
    case "rate":
      return t(
        "Limite GitHub atteinte. Réessaie plus tard.",
        "GitHub limit reached. Try again later.",
      )
    case "network":
      return t(
        "GitHub est inaccessible. Vérifie ta connexion.",
        "Can’t reach GitHub. Check your connection.",
      )
    case "location":
      return t(
        "Utilise un dossier local accessible en écriture.",
        "Use a writable folder on a local drive.",
      )
    case "admin":
      return t(
        "Relance Plume sans droits administrateur.",
        "Restart Plume without administrator privileges.",
      )
    case "unavailable":
      return t("Mise à jour manuelle sur GitHub.", "Update manually on GitHub.")
    case "busy":
      return t("Une autre opération est en cours.", "Another operation is in progress.")
    case "tracking":
      return t("Termine le suivi avant de redémarrer.", "Finish tracking before restarting.")
    case "launch":
      return t(
        "Échec du lancement. Version précédente rétablie.",
        "Launch failed. Previous version restored.",
      )
    case "recovery":
      return t(
        "Remplacement interrompu. Vérifie le fichier .previous dans le dossier de Plume.",
        "Update interrupted. Check the .previous file in the Plume folder.",
      )
    case "changed":
      return t(
        "Version modifiée. Relance la vérification.",
        "The release changed. Check again.",
      )
    case "install":
      return t(
        "Remplacement impossible. Ferme les autres copies de Plume.",
        "Can’t replace Plume. Close any other copies.",
      )
    default:
      return t("Impossible de vérifier cette version.", "Couldn’t verify this release.")
  }
}

export function useUpdates(auto: boolean, diagnostic: boolean, openNews: () => void) {
  const [upgradedFrom, setUpgradedFrom] = useState("")
  const [summaryFrom, setSummaryFrom] = useState<string | null>(null)
  const [offer, setOffer] = useState<Offer | null>(null)
  const [status, setStatus] = useState<Status>("idle")
  const [error, setError] = useState("")
  const busy = useRef(false)
  async function check() {
    if (busy.current) return
    busy.current = true
    setStatus("checking")
    setOffer(null)
    try {
      const result = await invoke<Offer | null>("check_update")
      setOffer(result)
      setStatus(result ? "available" : "current")
    } catch (e) {
      setStatus("error")
      setError(String(e))
    } finally {
      busy.current = false
    }
  }
  async function install() {
    if (!offer || busy.current) return
    busy.current = true
    setStatus("installing")
    try {
      const restarting = await invoke<boolean>("install_update", { version: offer.version })
      if (!restarting) setStatus("available")
    } catch (e) {
      setOffer(null)
      setStatus("error")
      setError(String(e))
    } finally {
      busy.current = false
    }
  }
  useEffect(() => {
    if (diagnostic) return
    try {
      const previous = localStorage.getItem("plume.version")
      if (previous && isUpgrade(previous, version)) {
        setUpgradedFrom(previous)
        setSummaryFrom(previous)
        openNews()
        localStorage.setItem("plume.summaryFrom", previous)
      } else if (previous === version) {
        const saved = localStorage.getItem("plume.summaryFrom")
        if (isUpgrade(saved, version)) setSummaryFrom(saved)
      } else {
        localStorage.removeItem("plume.summaryFrom")
      }
      localStorage.setItem("plume.version", version)
    } catch {
      /* Updates also work without saved preferences. */
    }
    if (auto) void check()
  }, [])
  const dismissNews = () => setUpgradedFrom("")
  return { offer, status, check, install, error, upgradedFrom, summaryFrom, dismissNews }
}

function Summary({ lines }: { lines: string[] }) {
  return (
    <ul>
      {lines.map((line) => (
        <li key={line}>{line}</li>
      ))}
    </ul>
  )
}

type UpdateProps = {
  updates: ReturnType<typeof useUpdates>
  auto: boolean
  setAuto: (value: boolean) => void
  tracking: boolean
  close: () => void
}
export function Updates({ updates, auto, setAuto, tracking, close }: UpdateProps) {
  const { t, size, language } = useI18n()
  const { status, offer, check, install, error, upgradedFrom, summaryFrom } = updates
  const pending = offer ? [offer, ...(offer.previous ?? [])] : []
  const installing = status === "installing"
  const running = installing || status === "checking"
  const autoLabel = t("Vérifier au démarrage", "Check at startup")
  const [linkError, setLinkError] = useState(false)
  return (
    <Dialog
      title={
        upgradedFrom
          ? t("Mise à jour réussie", "Update complete")
          : t("Mises à jour", "Updates")
      }
      close={() => {
        if (installing) return
        updates.dismissNews()
        close()
      }}
      lock={installing}
    >
      <div className="updateSheet">
        <div className="row updateRow">
          <b>
            Plume {upgradedFrom ? upgradedFrom + " → " : ""}
            {version}
          </b>
          <i />
          <Btn
            label={
              status === "checking"
                ? t("Vérification…", "Checking…")
                : t("Vérifier maintenant", "Check now")
            }
            action={check}
            disabled={running}
            icon={RefreshCw}
          />
        </div>
        <div aria-live="polite">
          {status === "current" && (
            <div className="row updateStatus">
              <Check />
              {t("Plume est à jour.", "Plume is up to date.")}
            </div>
          )}
          {status === "error" && (
            <p className="updateError" role="alert">
              {message(t, error)}
            </p>
          )}
          {offer && (
            <div className="offer">
              <div className="row">
                <b>Plume {offer.version}</b>
                <i />
                <span>
                  {offer.preview ? t("Préversion · ", "Preview · ") : ""}
                  {size(offer.size)}
                </span>
              </div>
              <Summary lines={highlights(pending, version, offer.version, language)} />
              {tracking && <p>{message(t, "tracking")}</p>}
              {installing ? (
                <div role="status" className="row">
                  <LoaderCircle className="spin" />
                  {t("Mise à jour en cours…", "Updating Plume…")}
                </div>
              ) : (
                <Btn
                  label={t("Installer et relancer", "Install and restart")}
                  style="primary"
                  icon={Download}
                  disabled={tracking}
                  action={install}
                />
              )}
            </div>
          )}
        </div>
        <div className="row updateRow">
          <b>{autoLabel}</b>
          <i />
          <Switch
            label={autoLabel}
            enabled={auto}
            disabled={running}
            set={() => {
              setAuto(!auto)
              if (!auto) void check()
            }}
          />
        </div>
        <div className="releaseNotes">
          {!offer && (
            <>
              <b>
                {summaryFrom && !upgradedFrom
                  ? t("Nouveautés depuis la ", "What’s new since ") + summaryFrom
                  : t("Nouveautés", "What’s new")}
              </b>
              <Summary lines={highlights(releases, summaryFrom, version, language)} />
            </>
          )}
          <details>
            <summary>{t("Historique des versions", "Version history")}</summary>
            {[...pending, ...releases].map((note) => (
              <div key={note.version}>
                <b>{note.version}</b>
                <Summary lines={note[language]} />
              </div>
            ))}
          </details>
        </div>
        <button
          className="link"
          disabled={installing}
          onClick={() => {
            setLinkError(false)
            void invoke("tool", { id: "plume-releases" }).catch(() => setLinkError(true))
          }}
        >
          {t("Versions sur GitHub", "Releases on GitHub")}
          <ExternalLink />
        </button>
        {linkError && (
          <span role="alert">{t("Ouverture impossible.", "Couldn’t open the link.")}</span>
        )}
      </div>
    </Dialog>
  )
}
