import { createContext } from "react"
import type { AppInfo } from "./model"

type ReadIcons = (ids: string[]) => Promise<Record<string, string>>
type Slot = { app: AppInfo; display: (url: string) => void }
const capacity = 192
const batchSize = 24

// Each inventory response supplies fresh AppInfo objects. Keeping the object as
// the cache key also distinguishes a reinstall that reused the same Windows ID.
export class AppIcons {
  private catalog = new Map<string, AppInfo>()
  private cache = new Map<AppInfo, string>()
  private missing = new WeakSet<AppInfo>()
  private slots = new Map<Element, Slot>()
  private visible = new Set<Slot>()
  private observer?: IntersectionObserver
  private scheduled = false

  constructor(private read: ReadIcons) {}

  replaceCatalog(apps: AppInfo[]) {
    this.catalog = new Map(apps.map((app) => [app.id, app]))
    for (const app of this.cache.keys())
      if (this.catalog.get(app.id) !== app) this.cache.delete(app)
    for (const slot of this.visible)
      if (this.catalog.get(slot.app.id) !== slot.app) slot.display("")
  }

  watch(node: Element, app: AppInfo, display: Slot["display"]) {
    const slot = { app, display }
    this.slots.set(node, slot)
    this.observer ??= new IntersectionObserver((entries) => {
      for (const entry of entries) {
        const current = this.slots.get(entry.target)
        if (!current) continue
        if (!entry.isIntersecting) {
          this.visible.delete(current)
          current.display("")
          continue
        }
        this.visible.add(current)
        const { app, display } = current
        const cached = this.cache.get(app)
        if (cached) {
          this.cache.delete(app)
          this.cache.set(app, cached)
          display(cached)
        } else if (this.catalog.get(app.id) === app && !this.missing.has(app)) {
          this.schedule()
        }
      }
    })
    this.observer.observe(node)
    return () => {
      this.observer?.unobserve(node)
      this.slots.delete(node)
      this.visible.delete(slot)
    }
  }

  reject(app: AppInfo) {
    this.missing.add(app)
    this.cache.delete(app)
    for (const slot of this.visible) if (slot.app === app) slot.display("")
  }

  private schedule() {
    if (this.scheduled) return
    this.scheduled = true
    // Let scrolling settle for a frame. Determine the batch at dispatch time.
    setTimeout(() => void this.flush(), 32)
  }

  private async flush() {
    const batch = new Set<AppInfo>()
    for (const { app } of this.visible) {
      if (this.catalog.get(app.id) === app && !this.cache.has(app) && !this.missing.has(app))
        batch.add(app)
      if (batch.size === batchSize) break
    }
    if (!batch.size) {
      this.scheduled = false
      return
    }
    const result = await this.read([...batch].map((app) => app.id)).catch(() => null)
    for (const app of batch) {
      if (this.catalog.get(app.id) !== app) continue
      const url = result?.[app.id]
      if (typeof url !== "string" || !url.startsWith("data:image/png;base64,iVBORw0KGgo")) {
        this.missing.add(app)
        continue
      }
      this.cache.set(app, url)
      for (const slot of this.visible) if (slot.app === app) slot.display(url)
    }
    // Keep the visible set even on a very large screen, plus a bounded history.
    if (this.cache.size > capacity) {
      const inView = new Set([...this.visible].map((slot) => slot.app))
      for (const app of this.cache.keys()) {
        if (!inView.has(app)) this.cache.delete(app)
        if (this.cache.size <= capacity) break
      }
    }
    this.scheduled = false
    this.schedule()
  }
}

export const IconContext = createContext<AppIcons | null>(null)
