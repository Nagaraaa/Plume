import { useLayoutEffect, useRef, useState, type MouseEvent } from "react"
import { Archive, Copy, Ellipsis, LockKeyhole, RotateCcw, Shield } from "lucide-react"
import { useI18n } from "./i18n"
import type { Finding } from "./model"
import { lockedReason } from "./findingReason"
import { isMachineItem } from "./findingSelection"

type Options = {
  visible: Finding[]
  actionable: Set<string>
  ignored: string[]
  saved?: boolean
  preview?: boolean
  nameOnly?: boolean
  denied?: string[]
  copy: (path: string) => void
  apply: (item: Finding) => void
}
type Menu = { item: Finding; trigger: HTMLButtonElement; left: number; top: number }

// Only the current view's eligible rows can initiate a change. Captions are
// explanatory and never grant permission. A row action ignores other checkboxes.
export function useFindingMenu({
  visible,
  actionable,
  ignored,
  saved,
  preview,
  nameOnly,
  denied,
  copy,
  apply,
}: Options) {
  const locale = useI18n()
  const { t } = locale
  const [menu, setMenu] = useState<Menu | null>(null)
  const panel = useRef<HTMLDivElement>(null)
  const open = menu && visible.includes(menu.item) ? menu : null
  const close = () => setMenu(null)
  const moreLabel = t("Plus d’options", "More options")

  const reason = (item: Finding) => lockedReason(item, { preview, nameOnly, ignored }, locale)

  useLayoutEffect(() => {
    const el = panel.current
    if (!el || !open) return
    const rect = el.getBoundingClientRect()
    el.style.left = Math.max(8, Math.min(open.left, window.innerWidth - rect.width - 8)) + "px"
    el.style.top = Math.max(8, Math.min(open.top, window.innerHeight - rect.height - 8)) + "px"
    el.querySelector("button")?.focus({ preventScroll: true })
    window.addEventListener("resize", close)
    return () => window.removeEventListener("resize", close)
  }, [open])

  function context(item: Finding, event: MouseEvent<HTMLDivElement>) {
    event.preventDefault()
    const trigger = event.currentTarget.querySelector<HTMLButtonElement>(".findingMore")
    if (trigger) setMenu({ item, trigger, left: event.clientX, top: event.clientY })
  }
  function trigger(item: Finding) {
    return (
      <button
        type="button"
        className="btn square flat findingMore"
        aria-label={moreLabel}
        aria-description={item.path}
        title={moreLabel}
        aria-expanded={open?.item === item}
        aria-haspopup="menu"
        onClick={(event) => {
          const button = event.currentTarget
          if (open?.trigger === button) return close()
          const { right, bottom } = button.getBoundingClientRect()
          setMenu({ item, trigger: button, left: right - 240, top: bottom + 3 })
        }}
      >
        <Ellipsis />
      </button>
    )
  }
  function action(item: Finding, style: "row" | "menu" | "individual" = "row") {
    if (!actionable.has(item.id) || (!saved && isMachineItem(item))) return null
    const Icon = saved ? RotateCcw : item.systemBin ? Shield : Archive
    const label = saved
      ? t("Restaurer", "Restore")
      : denied?.includes(item.id)
        ? t("Réessayer", "Retry")
        : item.systemBin
          ? t("Retirer avec Windows", "Remove with Windows")
          : t("Mettre en quarantaine", "Move to quarantine")
    return (
      <button
        type="button"
        role={style === "menu" ? "menuitem" : undefined}
        className={
          style === "menu" ? undefined : style === "row" ? "btn flat rowAction" : "btn"
        }
        aria-label={style === "row" ? label + " · " + item.path : undefined}
        onClick={() => {
          close()
          apply(item)
        }}
      >
        <Icon />
        {label}
      </button>
    )
  }
  function dismiss() {
    close()
    open?.trigger.focus({ preventScroll: true })
  }
  const popup = open && (
    <div
      className="menu findingMenu"
      role="menu"
      aria-label={open.item.path}
      ref={panel}
      onBlur={(e) => {
        if (e.relatedTarget !== open.trigger && !e.currentTarget.contains(e.relatedTarget))
          close()
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape" || e.key === "Tab") {
          e.stopPropagation()
          e.preventDefault()
          dismiss()
        } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault()
          const buttons = Array.from(e.currentTarget.querySelectorAll("button"))
          const index = buttons.indexOf(e.target as HTMLButtonElement)
          buttons[
            (index + (e.key === "ArrowDown" ? 1 : -1) + buttons.length) % buttons.length
          ].focus()
        }
      }}
    >
      {actionable.has(open.item.id) ? (
        action(open.item, "menu")
      ) : (
        <div className="findingReason row">
          <LockKeyhole />
          {reason(open.item)}
        </div>
      )}
      <button
        type="button"
        role="menuitem"
        onClick={() => {
          copy(open.item.path)
          dismiss()
        }}
      >
        <Copy />
        {t("Copier le chemin", "Copy path")}
      </button>
    </div>
  )
  return { action, trigger, context, reason, popup, close }
}
