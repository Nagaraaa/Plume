import { useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { ArrowUpRight, ChevronRight, FolderOpen } from "lucide-react"
import { useI18n, type Translator } from "./i18n"
import {
  isCreativeApp,
  isRiotGame,
  vendorGuide,
  type AppInfo,
  type uninstallNotes,
} from "./model"

type Notice = ReturnType<typeof uninstallNotes>[number]
type ShowApps = (title: string, apps: AppInfo[]) => void

function alternative(id: string, t: Translator) {
  switch (id) {
    case "ea-app":
      return t(
        "Dans Programmes et fonctionnalités, sélectionnez EA app, puis Désinstaller.",
        "In Programs and Features, select the EA app, then Uninstall.",
      )
    case "ubisoft-connect":
      return t(
        "Avant de réinstaller Ubisoft Connect, copiez vos sauvegardes hors du dossier du lanceur.",
        "Before reinstalling Ubisoft Connect, copy your saves outside the launcher folder.",
      )
    case "adobe-creative-cloud":
      return t(
        "Après avoir retiré les applications de la suite, utilisez le désinstalleur fourni par Adobe.",
        "Once the other Creative Cloud apps are gone, use Adobe’s uninstaller.",
      )
    case "adobe-apps":
      return t(
        "Dans Creative Cloud, ouvrez le menu … de l’application et choisissez Désinstaller.",
        "In Creative Cloud, open the app’s … menu and select Uninstall.",
      )
    case "riot-vanguard":
      return t(
        "Clic droit sur l’icône Vanguard près de l’horloge, puis Avancé → Désinstaller Vanguard.",
        "Right-click the Vanguard icon in the system tray, then select Advanced → Uninstall Vanguard.",
      )
  }
}

export function VendorNotice({
  note,
  app,
  catalog,
  showApps,
  blocked = false,
}: {
  note: Notice
  app?: AppInfo
  catalog: AppInfo[]
  showApps: ShowApps
  blocked?: boolean
}) {
  const { t, term } = useI18n()
  const [error, setError] = useState("")
  const [eaGame, setEaGame] = useState(false)
  const { id } = note
  const related =
    app && id === "adobe-creative-cloud"
      ? catalog.filter(isCreativeApp)
      : app && vendorGuide(app) === "riot-vanguard"
        ? catalog.filter(isRiotGame)
        : []
  const suite = id === "adobe-creative-cloud"
  async function tool(id: string) {
    setError("")
    try {
      await invoke("tool", { id })
    } catch {
      setError(t("Ouverture impossible.", "Couldn’t open this page."))
    }
  }
  async function saves() {
    if (!app) return
    setError("")
    try {
      await invoke("show_ubisoft_saves", { id: app.id })
    } catch {
      setError(
        t(
          "Dossier de sauvegardes introuvable. Consultez le guide Ubisoft.",
          "Can’t locate the saves folder. See the Ubisoft guide.",
        ),
      )
    }
  }
  return (
    <div className="uninstallNote" role="note">
      <span>{(blocked && alternative(id, t)) || term(note.text)}</span>{" "}
      <span className="vendorActions">
        {app && id === "ea-app" && !blocked && (
          <button className="link" aria-expanded={eaGame} onClick={() => setEaGame(!eaGame)}>
            {t("Retirer un jeu", "Remove a game")}
            <ChevronRight aria-hidden="true" />
          </button>
        )}
        {app && id === "ea-app" && blocked && (
          <button className="link" onClick={() => tool("programs")}>
            {t("Programmes Windows", "Programs and Features")}
            <ArrowUpRight aria-hidden="true" />
          </button>
        )}
        {app && id === "ubisoft-connect" && (
          <button className="link" onClick={saves}>
            <FolderOpen aria-hidden="true" />
            {t("Voir les sauvegardes", "Show local saves")}
          </button>
        )}
        {related.length > 0 && (
          <button
            className="link"
            onClick={() => showApps(suite ? "Adobe Creative Cloud" : "Riot Vanguard", related)}
          >
            {suite ? t("Voir les applications", "View apps") : t("Voir les jeux", "View games")}
            {" (" + related.length + ")"}
            <ChevronRight aria-hidden="true" />
          </button>
        )}
        <button className="link" onClick={() => tool(id)}>
          {term(note.label)}
          <ArrowUpRight aria-hidden="true" />
        </button>
      </span>
      {eaGame && (
        <div className="vendorDetail">
          {t(
            "Dans EA app, sélectionnez le jeu, puis Gérer → Désinstaller.",
            "In the EA app, select the game, then Manage → Uninstall.",
          )}{" "}
          <button className="link" onClick={() => tool("programs")}>
            {t("Essayer avec Windows", "Try with Windows")}
            <ArrowUpRight aria-hidden="true" />
          </button>
        </div>
      )}
      {error && <div role="alert">{error}</div>}
    </div>
  )
}
