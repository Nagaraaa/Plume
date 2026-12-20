import type { AppInfo, Log } from "./model"
import { sameInstallation, scanMatchesInventory } from "./model"

export type Removal = { app: AppInfo; receipt: string }
export type SearchTarget = {
  name: string
  removal?: Removal
  completed?: boolean
  lastMode?: "standard" | "deep"
  external?: "game" | "app"
  preview?: AppInfo
  pending?: string
}
export type RecentTarget = SearchTarget & { date?: string }
type PreviewTarget = { name: string; preview: AppInfo; pending?: string; date?: string }
const key = (name: string) => name.trim().toLowerCase()

const stillPresent = "Entrée toujours présente"
const previewLimit = 5

function isUninstallEvent(action: string) {
  return (
    action === stillPresent ||
    action === "Entrée retirée de Windows" ||
    action === "Redémarrage demandé" ||
    action === "Vérification impossible" ||
    action.startsWith("Désinstallation ")
  )
}

export function unconfirmedTargets(
  pending: SearchTarget | null | undefined,
  history: Log[],
  installed: AppInfo[],
): PreviewTarget[] {
  const rows: PreviewTarget[] = []
  const seen = new Set<string>()
  // Count protected apps too. A name shared with a protected app is ambiguous.
  const byName = new Map<string, AppInfo | null>()
  for (const app of installed) {
    const id = key(app.name)
    byName.set(id, byName.has(id) ? null : app)
  }

  const previous = pending?.preview
  if (previous && pending?.pending?.trim() && key(pending.name) === key(previous.name)) {
    const id = key(previous.name)
    seen.add(id)
    const current = byName.get(id)
    // A disappeared installation can still be checked by the native session.
    // A replacement must never inherit either the token or an older suggestion.
    const matches = current
      ? sameInstallation(previous, current)
      : current === undefined && scanMatchesInventory(previous, installed, true)
    if (id && matches && !previous.protected && !previous.missing) {
      rows.push({ name: previous.name, preview: current ?? previous, pending: pending.pending })
    }
  }

  // Native history is newest first. Other actions (e.g. startup changes)
  // do not supersede an uninstall. No identifier or token comes from the log.
  for (const entry of history) {
    if (rows.length >= previewLimit) break
    if (!entry || typeof entry.name !== "string" || typeof entry.action !== "string") continue
    const id = key(entry.name)
    if (!id || seen.has(id) || !isUninstallEvent(entry.action)) continue
    seen.add(id)
    if (entry.action !== stillPresent || typeof entry.date !== "string") continue
    const app = byName.get(id)
    if (!app || app.protected || app.missing) continue
    rows.push({ name: app.name, preview: app, date: entry.date })
  }
  return rows
}

// A history entry is a search suggestion, never proof that an app is gone.
// A fresh install or a later failed attempt supersedes an older successful log.
export function recentTargets(session: Removal[], history: Log[], installed: AppInfo[]) {
  const result = new Map<string, RecentTarget>()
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
  // Only remember the mode of the latest scan on this uninstall. History
  // is newest first. It must never supply an installation ID or a receipt.
  const modes = new Map<string, "standard" | "deep">()
  for (const entry of history) {
    if (!entry || typeof entry.name !== "string" || typeof entry.date !== "string") continue
    const name = entry.name.trim()
    const id = key(name)
    if (blocked.has(id)) continue
    const scan = /^Analyse (ciblée|approfondie) · \d+ résultats?( · Partielle)?$/.exec(entry.action)
    if (scan && !modes.has(id)) modes.set(id, scan[1] === "ciblée" ? "standard" : "deep")
    if (entry.action === "Entrée retirée de Windows") {
      const current = result.get(id)
      if (current) current.date = entry.date
      else if (name.length >= 3 && name.length <= 150 && !/[\\/:\r\n]/.test(name))
        result.set(id, { name, date: entry.date })
      const target = result.get(id)
      if (target && modes.has(id)) target.lastMode = modes.get(id)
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

// A launcher may exit early and finish after Plume closes. Offer the recorded
// name separately, never a receipt or a claim that the uninstall succeeded.
export function delayedTargets(history: Log[], installed: AppInfo[], known: RecentTarget[]) {
  const seen = new Set([...installed, ...known].map((a) => key(a.name)))
  const result: RecentTarget[] = []
  for (const entry of history) {
    if (!entry || typeof entry.name !== "string" || typeof entry.action !== "string") continue
    const name = entry.name.trim()
    const id = key(name)
    if (seen.has(id) || !isUninstallEvent(entry.action)) continue
    seen.add(id)
    if (entry.action !== stillPresent || typeof entry.date !== "string") continue
    if (name.length >= 3 && name.length <= 150 && !/[\\/:\r\n]/.test(name))
      result.push({ name, date: entry.date })
    if (result.length === previewLimit) break
  }
  return result
}
