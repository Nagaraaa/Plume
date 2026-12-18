const assert = require("node:assert/strict")
const { version } = require("../package.json")

module.exports = async function updatesPreview({ p, btn, check, snap }) {
  const calls = async (checks, installRequested = false) => {
    const expected = Array(checks).fill(["check_update", {}])
    if (installRequested) expected.push(["install_update", { version: module.exports.patch(2) }])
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
    await sheet.locator(".offer")
      .getByText(english ? "One fix." : "Un détail corrigé.", { exact: true })
      .waitFor()
    assert.ok((await sheet.innerText()).includes("Plume " + require("../package.json").version))
    await sheet.getByText(english ? /Preview ·/ : /Préversion ·/).waitFor()
    assert.deepEqual(await sheet.locator(".offer li").allTextContents(), english
      ? ["One fix.", "Scans are faster."]
      : ["Un détail corrigé.", "Le scan est plus rapide."])
    assert.equal(await sheet.locator(".releaseNotes > ul").count(), 0)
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
        localStorage.setItem("plume.version", "0.9.2")
      },
      en ? "en" : "fr",
    )
    await p.reload()
    const news = p.getByRole("dialog", {
      name: en ? "Update complete" : "Mise à jour réussie",
      exact: true,
    })
    await news.getByText("Plume 0.9.2 → " + version, { exact: true }).waitFor()
    await news.getByText(en ? "What’s new" : "Nouveautés", { exact: true }).waitFor()
    const lines = await news.locator(".releaseNotes > ul li").allTextContents()
    assert.equal(lines.length, 3)
    assert.match(lines.join(" "), en ? /verified caches/ : /caches vérifiés/)
    assert.match(lines.join(" "), /KeePass, VLC/)
    assert.match(lines.join(" "), en ? /app caches and settings/ : /caches et de réglages/)
    assert.doesNotMatch(lines.join(" "), /automati/)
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
      .getByText(en ? "Version history" : "Historique des versions", { exact: true })
      .click()
    await news.getByText("0.8.0", { exact: true }).waitFor()
    await check()
    await news.getByRole("button", { name: en ? "Close" : "Fermer", exact: true }).click()
    await news.waitFor({ state: "hidden" })
    await calls(0)
    if (!en) {
      await open()
      await dialog.getByText("Plume " + version, { exact: true }).waitFor()
      await dialog.getByText("Nouveautés depuis la 0.9.2", { exact: true }).waitFor()
      assert.deepEqual(await dialog.locator(".releaseNotes > ul li").allTextContents(), lines)
      await close()
    }
    await p.reload()
    await btn(en ? "Settings" : "Réglages").waitFor()
    await p.waitForFunction((v) => localStorage.getItem("plume.version") === v, version)
    assert.equal(await p.getByRole("dialog").count(), 0)
    await calls(0)
  }
  await open()
  await dialog.getByText("Nouveautés depuis la 0.9.2", { exact: true }).waitFor()
  await close()
  const last = require("../src/releases.json")[1].version
  await p.evaluate(v => localStorage.setItem("plume.version", v), last)
  await p.reload()
  const short = p.getByRole("dialog", { name: "Mise à jour réussie" })
  await short.getByText("Plume " + last + " → " + version, { exact: true }).waitFor()
  assert.deepEqual(await short.locator(".releaseNotes > ul li").allTextContents(),
    require("../src/releases.json")[0].fr)
  await snap("updates-short")
  await short.getByRole("button", { name: "Fermer", exact: true }).click()
  await calls(0)
}

module.exports.patch = (steps) => {
  const [major, minor, patch] = version.split(".").map(Number)
  return [major, minor, patch + steps].join(".")
}
