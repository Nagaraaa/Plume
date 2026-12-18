import { useState, type ReactNode } from "react"
import { invoke } from "@tauri-apps/api/core"
import { ArrowUpRight, ChevronRight, RefreshCw, Settings } from "lucide-react"
import { Btn, Dialog, Logo } from "./components"
import { useI18n } from "./i18n"
import { sameInstallation, scanMatchesInventory, type AppInfo } from "./model"

export function BattleNetDownload() {
  const { t, language } = useI18n()
  const [failed, setFailed] = useState(false)
  return (
    <>
      <button
        className="link"
        onClick={() => {
          setFailed(false)
          void invoke("tool", { id: "battle-net-" + language }).catch(() => setFailed(true))
        }}
      >
        {t("Obtenir Battle.net", "Get Battle.net")}
        <ArrowUpRight aria-hidden="true" />
      </button>
      {failed && <span role="alert">{t("Page inaccessible.", "Couldn’t open page.")}</span>}
    </>
  )
}

export function BattleNetNote({
  games,
  launcherOnly,
  guide,
}: {
  games: AppInfo[]
  launcherOnly: boolean
  guide: (game: AppInfo) => void
}) {
  const { t } = useI18n()
  if (!games.length) return null
  return (
    <div className="uninstallNote battleNote" role="note">
      <span>
        {launcherOnly
          ? t(
              "Pour retirer aussi les jeux, désinstallez-les d’abord.",
              "If you also want to remove games, uninstall them before Battle.net.",
            )
          : t(
              "Blizzard peut demander de désinstaller chaque jeu dans Battle.net.",
              "Blizzard may require you to uninstall each game in Battle.net.",
            )}
      </span>
      <div className="row">
        {games.map((game) => (
          <button key={game.id} className="link" onClick={() => guide(game)}>
            {game.blizzard === "wow" ? "WoW" : "WoW Classic Era"}
            <ChevronRight aria-hidden="true" />
          </button>
        ))}
      </div>
    </div>
  )
}

export function BattleNetGuide({
  game,
  launcher,
  checkpoint,
  windows,
  refresh,
  scan,
  preview,
  close,
}: {
  game: AppInfo
  launcher: boolean
  checkpoint?: () => Promise<void>
  windows?: () => void
  refresh: () => Promise<AppInfo[] | undefined>
  scan: () => void
  preview: () => void
  close: () => void
}) {
  const { t, term } = useI18n()
  const [busy, setBusy] = useState(false)
  const [opened, setOpened] = useState(false)
  const [unavailable, setUnavailable] = useState(!launcher)
  const [stale, setStale] = useState(false)
  const [message, setMessage] = useState<ReactNode>(null)
  const open = async () => {
    setBusy(true)
    setMessage("")
    try {
      if (checkpoint) {
        try {
          await checkpoint()
        } catch (error) {
          setMessage(term(String(error)))
          return
        }
      }
      await invoke("open_battle_net", { id: game.id })
      setOpened(true)
    } catch {
      setUnavailable(true)
    } finally {
      setBusy(false)
    }
  }
  async function check() {
    setBusy(true)
    setMessage("")
    try {
      const absent = await invoke<boolean>("check_battle_net_game", { id: game.id })
      const apps = await refresh()
      if (!apps) throw new Error()
      // A filtered or incomplete inventory alone never proves removal. Even
      // when both checks agree, only offer a name search, without a receipt.
      if (absent && scanMatchesInventory(game, apps, true)) {
        scan()
        return
      }
      const matches = apps.filter((a) => a.id === game.id)
      if (absent || matches.length !== 1 || !sameInstallation(game, matches[0])) {
        setStale(true)
        setMessage(
          t(
            "La liste a changé. Sélectionnez à nouveau le jeu.",
            "The list changed. Select the game again.",
          ),
        )
      } else {
        setMessage(
          <>
            {t("Windows répertorie toujours ce jeu.", "Windows still lists this game.")}{" "}
            <button className="link" onClick={preview}>
              {t("Examiner sans supprimer", "Review without removing")}
            </button>
          </>,
        )
      }
    } catch {
      setMessage(
        t("Impossible de vérifier le retrait du jeu.", "Couldn’t verify game removal."),
      )
    } finally {
      setBusy(false)
    }
  }
  return (
    <Dialog
      title={t("Désinstaller avec Battle.net", "Uninstall with Battle.net")}
      close={() => {
        if (!busy) close()
      }}
      lock={busy}
    >
      <div className="battleGuide">
        <div className="row">
          <Logo item={game} />
          <b>{game.name}</b>
        </div>
        <p>
          {!windows &&
            !game.missing &&
            t(
              "Blizzard exige de passer par Battle.net. ",
              "Blizzard requires removal through Battle.net. ",
            )}
          {t("Choisissez cette version du jeu, puis ", "Select this game version, then ")}
          <Settings aria-hidden="true" /> {t("Options → Désinstaller.", "Options → Uninstall.")}
        </p>
        {game.shared && (
          <p className="uninstallNote">
            {t("Dossier partagé avec ", "Folder shared with ")}
            {game.shared}.
            {t(" Ne le supprimez pas manuellement.", " Don’t delete it manually.")}
          </p>
        )}
        {unavailable && !stale && (
          <p>
            {t(
              "Ouverture impossible. Ouvrez Battle.net vous-même ou réinstallez-le.",
              "Can’t start Battle.net. Open it yourself or reinstall it.",
            )}{" "}
            <BattleNetDownload />
          </p>
        )}
        {windows && !game.protected && !stale && (
          <button className="link" disabled={busy} onClick={windows}>
            {t("Essayer avec Windows", "Try with Windows")}
          </button>
        )}
        {message && <p role="status">{message}</p>}
      </div>
      <div className="row footer">
        <Btn label={t("Fermer", "Close")} disabled={busy} action={close} />
        <i />
        {!stale && (
          <Btn
            label={t("Vérifier le retrait", "Check removal")}
            icon={RefreshCw}
            style={opened || unavailable ? "primary" : ""}
            disabled={busy}
            action={check}
          />
        )}
        {!unavailable && !opened && !stale && (
          <Btn
            label={t("Ouvrir Battle.net", "Open Battle.net")}
            icon={ArrowUpRight}
            style="primary"
            disabled={busy}
            action={open}
          />
        )}
      </div>
    </Dialog>
  )
}
