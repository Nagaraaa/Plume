const assert = require("node:assert/strict")

module.exports = async function appIcons({ p, btn, check, snap }) {
  await p.setViewportSize({ width: 930, height: 620 })
  await p.evaluate(() => {
    localStorage.setItem("prefs", JSON.stringify({ language: "fr", theme: "dark" }))
  })
  await p.reload()
  const row = (name) => p.locator(".entry").filter({ has: btn("Détails de " + name) })
  const logo = (parent) => parent.locator(".logo img")
  const requests = () =>
    p.evaluate(() => window.calls.filter((c) => c.cmd === "app_icons").map((c) => c.opt.ids))
  const app = row("Atlas Studio")
  await logo(app).waitFor()
  await logo(row("Cadence Audio")).waitFor() // Microsoft Store
  const src = await logo(app).getAttribute("src")
  assert.match(src, /^data:image\/png;base64,/)
  assert(await logo(app).evaluate((img) => img.naturalWidth > 0 && img.alt === ""))
  assert(!(await requests()).flat().includes("app22"), "Offscreen icons were fetched")
  await btn("Détails de Atlas Studio").click()
  const inspector = p.locator(".inspector")
  await logo(inspector).waitFor()
  assert.equal(await logo(inspector).getAttribute("src"), src)
  await check()
  await snap("app-icons")
  await btn("Détails de Atlas Studio").click({ button: "right" })
  await p.getByRole("menuitem", { name: "Options de désinstallation", exact: true }).click()
  const dialog = p.getByRole("dialog")
  await logo(dialog).waitFor()
  assert.equal(await logo(dialog).getAttribute("src"), src)
  await btn("Annuler").click()
  await btn("Fermer les détails").click()
  await btn("Détails de Zéphyr").scrollIntoViewIfNeeded()
  await logo(row("Zéphyr")).waitFor()
  await btn("Détails de Atlas Studio").scrollIntoViewIfNeeded()
  await logo(app).waitFor()
  const batches = await requests()
  assert(batches.every((ids) => ids.length && ids.length <= 24))
  assert(batches.flat().includes("app22"))
  assert.equal(batches.flat().length, new Set(batches.flat()).size)

  // Reusing the ID after an update must not resurrect the previous image.
  await p.evaluate(() => {
    window.apps[0].name = "Atlas Studio 2"
    window.apps[0].version = "9.0"
    const invoke = window.__TAURI_INTERNALS__.invoke
    window.__TAURI_INTERNALS__.invoke = async (cmd, opt) => {
      const result = await invoke(cmd, opt)
      if (cmd === "app_icons" && opt.ids.includes("app0")) {
        result.app0 = "https://example.invalid/icon.png"
        result.app1 = "data:image/png;base64,iVBORw0KGgo="
      }
      return result
    }
  })
  await p.keyboard.press("F5")
  await p.waitForFunction(
    () => window.calls.filter((c) => c.cmd === "app_icons" && c.opt.ids.includes("app0")).length === 2,
  )
  await logo(row("Cadence Audio")).waitFor()
  await row("Atlas Studio 2").locator(".placeholder").waitFor()
  await row("Boreal Notes").locator(".placeholder").waitFor()
  assert.equal(await p.locator('img[src^="http"]').count(), 0)
  assert.equal(await p.evaluate(() => window.calls.some((c) => c.cmd === "uninstall")), false)
}
