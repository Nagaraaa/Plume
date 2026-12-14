import type { AppInfo, Log } from "./model"
import { scanMatchesInventory } from "./model"

export type Removal = { app: AppInfo; receipt: string }
export type SearchTarget = { name: string; removal?: Removal; completed?: boolean }
export type RecentTarget = SearchTarget & { date?: string }

// A history entry is a search suggestion, never proof that an app is gone.
// A fresh install or a later failed attempt supersedes an older successful log.
export function recentTargets(session: Removal[], history: Log[], installed: AppInfo[]) {
  const result = new Map<string, RecentTarget>()
  const key = (name: string) => name.trim().toLowerCase()
  const blocked = new Set(installed.map((a) => key(a.name)))
  for (const removal of session) {
    const { app, receipt } = removal
    const id = key(app.name)
    if (!receipt || !scanMatchesInventory(app, installed, true)) {
      blocked.add(id)
      continue
    }
    if (!result.has(id)) result.set(id, { name: app.name, removal })
  }
  for (const entry of history) {
    if (!entry || typeof entry.name !== "string" || typeof entry.date !== "string") continue
    const name = entry.name.trim()
    const id = key(name)
    if (blocked.has(id)) continue
    if (entry.action === "Entrée retirée de Windows") {
      const current = result.get(id)
      if (current) current.date = entry.date
      else if (name.length >= 3 && name.length <= 150 && !/[\\/:\r\n]/.test(name))
        result.set(id, { name, date: entry.date })
      blocked.add(id)
    } else if (
      [
        "Désinstallation demandée",
        "Entrée toujours présente",
        "Redémarrage demandé",
        "Désinstallation interrompue",
        "Vérification impossible",
      ].includes(entry.action)
    ) {
      blocked.add(id)
    }
  }
  return [...result.values()].slice(0, 20)
}
