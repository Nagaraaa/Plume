const assert = require("node:assert/strict")
const { version } = require("../package.json")

module.exports = async function updatesPreview({ p, btn, check, snap }) {
  const calls = async (checks, installRequested = false) => {
    const expected = Array(checks).fill(["check_update", {}])
    if (installRequested) expected.push(["install_update", { version: "0.12.7" }])
    const actual = await p.evaluate(() =>
      window.calls
        .filter(({ cmd }) => cmd === "check_update" || cmd === "install_update")
        .map(({ cmd, opt }) => [cmd, opt ?? {}]),
    )
    assert.deepEqual(actual, expected)
  }
  const simulate = (mode) => p.evaluate((value) => (window.simulate = value), mode)
  const dialog = p.getByRole("dialog", { name: "Mises à jour", exact: true })
  const auto = dialog.getByRole("switch", { name: "Vérifier au démarrage", exact: true })
  const open = async () => {
    await btn("Réglages").click()
    await btn("Mises à jour").click()
    await dialog.waitFor()
  }
  const close = async () => {
    await dialog.getByRole("button", { name: "Fermer", exact: true }).click()
    await dialog.waitFor({ state: "hidden" })
  }
  const offer = async (english) => {
    await simulate("update-available")
    await btn(english ? "Check now" : "Vérifier maintenant").click()
    const sheet = english ? p.getByRole("dialog", { name: "Updates", exact: true }) : dialog
    await sheet
      .getByText(english ? "One fix." : "Un détail corrigé.", { exact: true })
      .waitFor()
    assert.ok((await sheet.innerText()).includes("Plume " + require("../package.json").version))
    await sheet.getByText(english ? /Preview ·/ : /Préversion ·/).waitFor()
    await sheet
      .getByText((english ? "What’s new" : "Nouveautés") + " · " + version, { exact: true })
      .waitFor()
    const install = sheet.getByRole("button", {
      name: english ? "Install and restart" : "Installer et relancer",
      exact: true,
      disabled: false,
    })
    await install.waitFor()
    await check()
    await snap(english ? "en-updates" : "updates")
    await calls(english ? 1 : 3)
    return install
  }

  // A pre-updater profile has not opted into a network request.
  await p.evaluate(() => {
    localStorage.setItem("prefs", JSON.stringify({ theme: "dark", language: "fr" }))
  })
  await p.reload()
  await open()
  assert.equal(await p.evaluate(() => localStorage.getItem("plume.version")), version)
  assert.equal(await auto.getAttribute("aria-checked"), "false")
  await calls(0)
  await snap("updates-settings")
  await btn("Vérifier maintenant").click()
  await dialog.getByText("Plume est à jour.", { exact: true }).waitFor()
  await calls(1)
  await simulate("update-signature")
  await btn("Vérifier maintenant").click()
  await dialog.getByText("Signature de mise à jour invalide.", { exact: true }).waitFor()
  assert.equal(await btn("Installer et relancer").count(), 0)
  await calls(2)
  const install = await offer(false)
  await install.click()
  await p.waitForFunction(() => window.calls.some((c) => c.cmd === "install_update"))
  await install.waitFor()
  await close()
  await calls(3, true)

  await p.setViewportSize({ width: 1216, height: 780 })
  await p.reload()
  await btn("Réglages").click()
  await btn("English").click()
  await btn("Updates").click()
  await offer(true)
  await p.getByRole("dialog").getByRole("button", { name: "Close", exact: true }).click()
  await calls(1)
  await btn("Français").click()
  await p.waitForFunction(() => JSON.parse(localStorage.getItem("prefs")).language === "fr")

  // Explicit opt-in checks once immediately, then once per launch until disabled.
  await p.reload()
  await open()
  await calls(0)
  await auto.click()
  await p.waitForFunction(
    () => JSON.parse(localStorage.getItem("prefs")).checkUpdates === true,
  )
  await dialog.getByText("Plume est à jour.", { exact: true }).waitFor()
  await close()
  await calls(1)
  await p.reload()
  await p.waitForFunction(() => window.calls.some((c) => c.cmd === "check_update"))
  await open()
  assert.equal(await auto.getAttribute("aria-checked"), "true")
  await auto.click()
  await p.waitForFunction(
    () => JSON.parse(localStorage.getItem("prefs")).checkUpdates === false,
  )
  await close()
  await calls(1)
  await p.reload()
  await open()
  assert.equal(await auto.getAttribute("aria-checked"), "false")
  await close()
  await calls(0)

  // Returning users see the release summary once even if they are offline.
  for (const en of [true, false]) {
    await p.evaluate(
      (language) => {
        localStorage.setItem("prefs", JSON.stringify({ theme: "dark", language }))
        localStorage.setItem("plume.version", "0.8.0")
      },
      en ? "en" : "fr",
    )
    await p.reload()
    const news = p.getByRole("dialog", {
      name: en ? "Update complete" : "Mise à jour réussie",
      exact: true,
    })
    await news.getByText("Plume 0.8.0 → " + version, { exact: true }).waitFor()
    await news.getByText(en ? "What’s new" : "Nouveautés", { exact: true }).waitFor()
    assert.doesNotMatch(await news.innerText(), /GitHub ·|Windows x64/)
    const startup = news.getByRole("switch", {
      name: en ? "Check at startup" : "Vérifier au démarrage",
      exact: true,
    })
    assert.equal(
      await startup.locator("..").innerText(),
      en ? "Check at startup" : "Vérifier au démarrage",
    )
    await snap(en ? "en-updates-current" : "updates-current")
    await news
      .getByText(en ? "Previous versions" : "Versions précédentes", { exact: true })
      .click()
    await news.getByText("0.8.0", { exact: true }).waitFor()
    await check()
    await news.getByRole("button", { name: en ? "Close" : "Fermer", exact: true }).click()
    await news.waitFor({ state: "hidden" })
    await calls(0)
    if (!en) {
      await open()
      await dialog.getByText("Plume " + version, { exact: true }).waitFor()
      await close()
    }
    await p.reload()
    await btn(en ? "Settings" : "Réglages").waitFor()
    await p.waitForFunction((v) => localStorage.getItem("plume.version") === v, version)
    assert.equal(await p.getByRole("dialog").count(), 0)
    await calls(0)
  }
}
