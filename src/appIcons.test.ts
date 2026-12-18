import { afterEach, beforeEach, expect, it, vi } from "vitest"
import { AppIcons } from "./appIcons"
import type { AppInfo } from "./model"

const app = (id: string, version = "1") => ({ id, version } as AppInfo)
const png = "data:image/png;base64,iVBORw0KGgo="
const read = async (ids: string[]) => Object.fromEntries(ids.map((id) => [id, png]))
let show: (visible: boolean, ...nodes: Element[]) => void

beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal("IntersectionObserver", class {
    constructor(notify: (entries: Partial<IntersectionObserverEntry>[]) => void) {
      show = (isIntersecting, ...nodes) =>
        notify(nodes.map((target) => ({ target, isIntersecting })))
    }
    observe() {}
    unobserve() {}
  })
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

it("regroupe les icônes visibles, y compris les doublons liste/fiche, par lots de 24", async () => {
  const request = vi.fn(read)
  const icons = new AppIcons(request)
  const apps = Array.from({ length: 60 }, (_, i) => app(String(i)))
  const rows = apps.map(() => ({} as Element))
  const inspector = {} as Element
  const display = vi.fn()
  icons.replaceCatalog(apps)
  rows.forEach((node, i) => icons.watch(node, apps[i], () => {}))
  icons.watch(inspector, apps[0], display)
  show(true, ...rows.slice(0, 29), inspector)
  show(false, rows[28])
  await vi.runAllTimersAsync()
  expect(request.mock.calls.map(([ids]) => ids.length)).toEqual([24, 4])
  expect(request.mock.calls.flat(2)).toEqual(apps.slice(0, 28).map((a) => a.id))
  expect(display).toHaveBeenLastCalledWith(png)
  show(false, inspector)
  show(true, inspector)
  await vi.runAllTimersAsync()
  expect(request).toHaveBeenCalledTimes(2)
  expect(display).toHaveBeenLastCalledWith(png)
})

it("écarte une ancienne réponse si Windows réattribue l’identifiant", async () => {
  let release!: (images: Record<string, string>) => void
  const request = vi.fn(read).mockImplementationOnce(() => new Promise((done) => { release = done }))
  const icons = new AppIcons(request)
  const first = app("same")
  const next = app("same", "2")
  const node = {} as Element
  const display = vi.fn()
  icons.replaceCatalog([first])
  const stop = icons.watch(node, first, display)
  show(true, node)
  await vi.runAllTimersAsync()
  expect(request).toHaveBeenCalledTimes(1)
  stop()
  icons.replaceCatalog([next])
  icons.watch(node, next, display)
  show(true, node)
  release({ same: png + "old" })
  await vi.runAllTimersAsync()
  expect(display.mock.calls).toEqual([[png]])
  expect(request).toHaveBeenCalledTimes(2)
  icons.replaceCatalog([])
  expect(display).toHaveBeenLastCalledWith("")
})

it("ignore les URL externes, les réponses manquantes et les échecs de décodage", async () => {
  const request = vi.fn(read).mockResolvedValueOnce({
    other: "https://example.invalid/icon.png",
    corrupt: png,
  })
  const icons = new AppIcons(request)
  const apps = [app("other"), app("empty"), app("corrupt")]
  const nodes = apps.map(() => ({} as Element))
  const display = vi.fn()
  icons.replaceCatalog(apps)
  nodes.forEach((node, i) => icons.watch(node, apps[i], display))
  show(true, ...nodes)
  await vi.runAllTimersAsync()
  expect(display.mock.calls).toEqual([[png]])
  icons.reject(apps[2])
  expect(display).toHaveBeenLastCalledWith("")
  show(false, ...nodes)
  show(true, ...nodes)
  await vi.runAllTimersAsync()
  expect(request).toHaveBeenCalledTimes(1)
})

it("borne les icônes conservées quand on parcourt un grand inventaire", async () => {
  const request = vi.fn(read)
  const icons = new AppIcons(request)
  const apps = Array.from({ length: 240 }, (_, i) => app(String(i)))
  const nodes = apps.map(() => ({} as Element))
  icons.replaceCatalog(apps)
  nodes.forEach((node, i) => icons.watch(node, apps[i], () => {}))
  for (let i = 0; i < apps.length; i += 24) {
    const batch = nodes.slice(i, i + 24)
    show(true, ...batch)
    await vi.runAllTimersAsync()
    show(false, ...batch)
  }
  show(true, nodes[0], nodes[239])
  await vi.runAllTimersAsync()
  expect(request).toHaveBeenLastCalledWith(["0"])
})
