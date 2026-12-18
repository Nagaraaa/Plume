import { useContext, useEffect, useLayoutEffect, useRef, useState, ReactNode } from "react"
import { IconContext } from "./appIcons"
import {
  Copy,
  PackageOpen,
  Package,
  PanelsTopLeft,
  Search,
  Check,
  X,
  type LucideIcon,
} from "lucide-react"
import type { AppInfo } from "./model"
import { useI18n } from "./i18n"

export function Btn({
  title,
  icon: Icon,
  label,
  action,
  style = "",
  disabled = false,
}: {
  title?: string
  icon?: LucideIcon
  label?: string
  action: () => void
  style?: string
  disabled?: boolean
}) {
  return (
    <button
      type="button"
      aria-label={title || label}
      title={title}
      className={"btn " + style + (label ? "" : " square")}
      onClick={action}
      disabled={disabled}
    >
      {Icon && <Icon />}
      {label}
    </button>
  )
}
export function Empty({
  icon: I = PackageOpen,
  children,
}: {
  icon?: LucideIcon
  children: ReactNode
}) {
  return (
    <div className="empty">
      <I />
      {children}
    </div>
  )
}
export function CheckBox({
  checked,
  set,
  label,
}: {
  checked: boolean
  set: (shift: boolean) => void
  label: string
}) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-label={label}
      aria-checked={checked}
      className="check"
      onClick={(e) => {
        e.stopPropagation()
        set(e.shiftKey)
      }}
    >
      {checked && <Check />}
    </button>
  )
}
export function Switch({
  enabled,
  set,
  label,
  description,
  disabled = false,
}: {
  enabled: boolean
  set: () => void
  label: string
  description?: string
  disabled?: boolean
}) {
  return (
    <button
      role="switch"
      disabled={disabled}
      aria-label={label}
      aria-description={description}
      aria-checked={enabled}
      onClick={set}
    >
      <span />
    </button>
  )
}
export function toggle(list: string[], id: string) {
  return list.includes(id) ? list.filter((x) => x !== id) : [...list, id]
}
export function Logo({ item }: { item: AppInfo }) {
  const icons = useContext(IconContext)
  const ref = useRef<HTMLSpanElement>(null)
  const [src, setSrc] = useState("")
  useLayoutEffect(() => {
    setSrc("")
    return icons?.watch(ref.current!, item, setSrc)
  }, [icons, item])
  const initial = item.name.trim().charAt(0).toUpperCase()
  return (
    <span ref={ref} aria-hidden="true"
      className={src ? "logo" : "logo placeholder c" + ((item.name.charCodeAt(1) || 0) % 6)}>
      {src ? (
        <img src={src} alt="" draggable={false} onError={() => icons?.reject(item)} />
      ) : item.kind === "Store" ? <PanelsTopLeft /> : initial || <Package />}
    </span>
  )
}
export function Detail({
  label,
  value,
  copy,
}: {
  label: string
  value: string
  copy?: (v: string) => void
}) {
  const { t } = useI18n()
  return (
    <div className="field">
      <small>{label}</small>
      <div title={value}>
        {value || "—"}
        {value && copy && (
          <Btn
            title={t("Copier", "Copy") + " · " + label}
            icon={Copy}
            style="flat tiny"
            action={() => copy(value)}
          />
        )}
      </div>
    </div>
  )
}
export function Dialog({
  title,
  close,
  children,
  lock = false,
}: {
  title: string
  close: () => void
  children: ReactNode
  lock?: boolean
}) {
  const { t } = useI18n()
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const el = ref.current!
    el.showModal()
    return () => el.close()
  }, [])
  return (
    <dialog
      ref={ref}
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
      aria-label={title}
    >
      <div className="row">
        <h2>{title}</h2>
        <i />
        <Btn
          title={t("Fermer", "Close")}
          icon={X}
          style="flat"
          action={close}
          disabled={lock}
        />
      </div>
      {children}
    </dialog>
  )
}
export function SearchBox({
  term,
  set,
  hint,
  leading,
}: {
  term: string
  set: (v: string) => void
  hint: string
  leading?: ReactNode
}) {
  const { t } = useI18n()
  return (
    <div className="search">
      {leading ?? <Search />}
      <input
        autoComplete="off"
        type="text"
        value={term}
        onChange={(e) => set(e.target.value)}
        aria-label={hint}
        placeholder={hint}
      />
      {term ? (
        <Btn title={t("Effacer", "Clear")} style="flat tiny" icon={X} action={() => set("")} />
      ) : (
        <kbd>Ctrl F</kbd>
      )}
    </div>
  )
}
