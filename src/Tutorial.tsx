import { useEffect, useRef, useState } from "react"
import {
  Check,
  ChevronLeft,
  ChevronRight,
  FileText,
  Folder,
  ScanLine,
  AudioLines,
  MousePointer2,
  RotateCcw,
  Settings2,
  Trash2,
} from "lucide-react"
import { useI18n } from "./i18n"
import "./tutorial.css"

// The illustrations are local examples. They have no controls or access to the inventory.
function Selection({ step }: { step: number }) {
  const { t } = useI18n()
  const apps = step === 0
  const restore = step === 3
  const Action = restore ? RotateCcw : Trash2
  const label = apps
    ? t("Désinstaller", "Uninstall")
    : restore
      ? t("Restaurer", "Restore")
      : t("Supprimer la sélection", "Remove selected")

  return (
    <div className={restore ? "tourList tourRestore" : "tourList"}>
      <div className="tourItem tourChosen">
        <span className="tourBox">
          <Check />
        </span>
        {apps ? <FileText /> : <Folder />}
        <div>
          {apps ? "Boreal Notes" : "Cache"}
          {restore && <div className="tourOrigin">Boreal Notes</div>}
        </div>
        <span>{apps ? t("38 Mo", "38 MB") : t("12 Mo", "12 MB")}</span>
      </div>
      {!restore && (
        <div className="tourItem">
          <span className="tourBox" />
          {apps ? <AudioLines /> : <Settings2 />}
          {apps ? "Cadence" : t("Préférences", "Preferences")}
          <span>{apps ? t("91 Mo", "91 MB") : t("4 Ko", "4 KB")}</span>
        </div>
      )}
      <div className="tourActions">
        {restore && (
          <span>
            <Trash2 />
            {t("Supprimer définitivement", "Delete permanently")}
          </span>
        )}
        <span className={apps ? "tourTarget tourRemove" : "tourTarget"}>
          <Action />
          {label}
        </span>
      </div>
      <MousePointer2 className="tourPointer" />
    </div>
  )
}

function ScanExample() {
  const { t } = useI18n()
  return (
    <div className="tourList tourScan">
      <div className="tourItem tourChosen">
        <span className="tourBox"><Check /></span>
        Normal
        <span>{t("Recommandé", "Recommended")}</span>
      </div>
      <div className="tourItem">
        <span className="tourBox" />
        {t("Avancé", "Advanced")}
      </div>
      <div className="tourActions">
        <span className="tourTarget"><ScanLine />{t("Scanner", "Scan")}</span>
      </div>
      <MousePointer2 className="tourPointer" />
    </div>
  )
}

export function Tutorial({ close }: { close: () => void }) {
  const { t } = useI18n()
  const ref = useRef<HTMLDialogElement>(null)
  const [step, setStep] = useState(0)
  const [play, setPlay] = useState(0)
  const steps = [
    [
      t("Désinstaller une application", "Uninstall an app"),
      t(
        "Cochez l’application, puis choisissez « Désinstaller ».",
        "Select the app, then choose Uninstall.",
      ),
    ],
    [
      t("Vérifier les résidus", "Review leftovers"),
      t(
        "Choisissez Normal ou Avancé, puis cliquez sur « Scanner ».",
        "Choose Normal or Advanced, then click Scan.",
      ),
    ],
    [
      t("Supprimer la sélection", "Remove selected"),
      t(
        "Cochez les éléments à supprimer, puis confirmez. Ils restent récupérables.",
        "Select the items to remove, then confirm. They can be restored.",
      ),
    ],
    [
      t("Restaurer un fichier", "Restore a file"),
      t(
        "Dans Récupération, cochez le fichier et choisissez « Restaurer ».",
        "In Recovery, select the file and choose Restore.",
      ),
    ],
  ]
  const last = step === steps.length - 1
  useEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])

  return (
    <dialog
      className="tour"
      ref={ref}
      aria-label={t("Tutoriel", "Tutorial")}
      aria-describedby="tourCopy"
      onCancel={(event) => {
        event.preventDefault()
        close()
      }}
      onKeyDown={(event) => {
        if (event.altKey || event.ctrlKey || event.metaKey) return
        if (event.key === "ArrowRight" && !last) setStep(step + 1)
        if (event.key === "ArrowLeft" && step > 0) setStep(step - 1)
      }}
    >
      <div className="row tourTop">
        <div className="tourProgress" aria-hidden="true">
          {steps.map((_, n) => (
            <span key={n} className={n <= step ? "filled" : ""} />
          ))}
        </div>
        <span>
          {step + 1} / {steps.length}
        </span>
        <i />
        <button type="button" className="btn flat" onClick={close}>
          {t("Passer", "Skip")}
        </button>
      </div>
      <div className="tourFrame">
        <div key={step + "-" + play} className="tourScene" aria-hidden="true">
          {step === 1 ? <ScanExample /> : <Selection step={step} />}
        </div>
        <button
          type="button"
          className="btn flat square tourReplay"
          title={t("Rejouer l’animation", "Replay animation")}
          onClick={() => setPlay(play + 1)}
        >
          <RotateCcw />
        </button>
      </div>
      <div id="tourCopy" aria-live="polite" aria-atomic="true">
        <h2>{steps[step][0]}</h2>
        <p>{steps[step][1]}</p>
      </div>
      <div className="row tourNav">
        <button
          type="button"
          className="btn flat"
          disabled={step === 0}
          onClick={() => setStep(step - 1)}
        >
          <ChevronLeft />
          {t("Précédent", "Back")}
        </button>
        <i />
        <button
          type="button"
          className="btn primary"
          onClick={() => (last ? close() : setStep(step + 1))}
        >
          {last ? t("Terminer", "Finish") : t("Suivant", "Next")}
          {last ? <Check /> : <ChevronRight />}
        </button>
      </div>
    </dialog>
  )
}
