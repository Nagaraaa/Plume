const assert = require("node:assert/strict")

module.exports = async function unconfirmedPreview({ p, btn, check, snap }) {
  const calls = (cmd) =>
    p.evaluate((cmd) => window.calls.filter((c) => c.cmd === cmd).map((c) => c.opt), cmd)
  const reset = async (after = "ask") => {
    await p.evaluate(
      (after) =>
        localStorage.setItem("prefs", JSON.stringify({ language: "fr", theme: "dark", after })),
      after,
    )
    await p.reload()
    await btn("Détails de Boreal Notes").waitFor()
  }
  const start = async (scenario, policy, after) => {
    await reset(after)
    await p.evaluate((s) => {
      window.simulate = s
      window.failWindowCheck = true
    }, scenario)
    await btn("Détails de Boreal Notes").click()
    await btn("Désinstaller").click()
    const choice = p.getByLabel("Résidus après désinstallation")
    assert.equal(await choice.inputValue(), after === "auto" ? "standard" : "ask")
    if (scenario === "success" && policy === "deep") {
      await check()
      await snap("choix-avant-retrait")
    }
    if (policy) await choice.selectOption(policy)
    await btn("Continuer").click()
  }
  const waiting = p.getByRole("dialog", { name: "Désinstallation non confirmée" })
  const recheck = btn("Vérifier à nouveau")
  const complete = p.getByRole("dialog", { name: "Désinstallation terminée" })
  await p.setViewportSize({ width: 930, height: 620 })
  await start("present", null, "auto")
  await waiting.waitFor()
  await recheck.waitFor()
  assert.equal((await calls("plugin:window|request_user_attention")).length, 1)
  assert.deepEqual(await calls("scan"), [])
  await check()
  await snap("non-confirmee")
  await waiting.getByRole("button", { name: /Recherche ciblée/ }).click()
  const preview = p.getByRole("status").filter({ hasText: "Application encore inscrite" })
  await preview.waitFor()
  const mode = p.getByLabel("Mode de recherche")
  assert.equal(await mode.locator("option[value=force]").count(), 0)
  assert.equal(await btn("Mettre en quarantaine").count(), 0)
  assert.equal(await p.getByRole("checkbox").count(), 0)
  await check()
  await snap("apercu-lecture")
  await mode.selectOption("deep")
  await p.waitForFunction(() => window.calls.filter((c) => c.cmd === "scan").length === 2)
  await preview.waitFor()
  const scans = await calls("scan")
  assert.deepEqual(
    scans.map((s) => s.mode),
    ["standard", "deep"],
  )
  assert(
    scans.every((s) => s.id === "app1" && s.preview && !s.receipt && !s.query && !s.target),
  )
  await btn("Retour").click()
  await waiting.waitFor()
  await recheck.click()
  await waiting.getByRole("alert").waitFor()
  assert.deepEqual(await calls("recheck_uninstall"), [{ id: "app1", pending: "trial-app1" }])
  await btn("Plus tard").click()
  await btn("Nettoyage").click()
  const review = p.getByRole("button", { name: /Boreal Notes.*Examiner/ })
  await review.click()
  await recheck.waitFor()
  await p.evaluate(() => {
    window.recheck = "success"
  })
  await recheck.click()
  await complete.waitFor()
  await complete.getByRole("button", { name: /Recherche approfondie/ }).click()
  await p.getByRole("status").filter({ hasText: "Entrée retirée de Windows" }).waitFor()
  const final = (await calls("scan")).at(-1)
  assert.equal(final.receipt, "receipt-app1")
  assert.equal(final.mode, "deep")
  assert(!final.preview)
  assert.equal((await calls("uninstall")).length, 1)
  assert.deepEqual(await calls("change_files"), [])

  await start("present")
  await p.evaluate(() => {
    window.recheck = "expired"
  })
  await recheck.click()
  await waiting.getByRole("alert").waitFor()
  assert.equal(await recheck.count(), 0)
  await p.keyboard.press("Escape")
  await waiting.waitFor({ state: "hidden" })
  assert.deepEqual(await calls("scan"), [])

  await reset()
  await p.evaluate(() => {
    window.sampleHistory = [
      { name: "Boreal Notes", date: "14/12/2026 10:15", action: "Entrée toujours présente" },
    ]
  })
  await btn("Nettoyage").click()
  await review.waitFor()
  await check()
  await snap("reprise-non-confirmee")
  await review.click()
  await waiting.waitFor()
  assert.equal(await recheck.count(), 0)
  await waiting.getByRole("button", { name: /Recherche approfondie/ }).click()
  await preview.waitFor()
  const [history] = await calls("scan")
  assert(history.preview && !history.receipt)
  assert.deepEqual(await calls("uninstall"), [])
  assert.deepEqual(await calls("change_files"), [])

  await start("success", "skip", "auto")
  await p.getByRole("dialog", { name: "Résultat" }).waitFor()
  assert.deepEqual(await calls("scan"), [])
  await start("success", "deep")
  await p.getByRole("status").filter({ hasText: "Entrée retirée de Windows" }).waitFor()
  assert.deepEqual(
    (await calls("scan")).map((s) => s.mode),
    ["deep"],
  )
  await start("success", "ask", "auto")
  await complete.waitFor()
  await btn("Plus tard").click()
  assert.deepEqual(await calls("scan"), [])
  await start("restart", "deep")
  await p.getByText(/Redémarrage demandé/).waitFor()
  assert.equal(await recheck.count(), 0)
  assert.deepEqual(await calls("scan"), [])
  await p.evaluate(() =>
    localStorage.setItem("prefs", JSON.stringify({ language: "en", theme: "light" })),
  )
  await p.reload()
  await p.evaluate(() => {
    window.simulate = "present"
  })
  await btn("Details for Boreal Notes").click()
  await btn("Uninstall").click()
  assert.equal(await p.getByLabel("Leftovers after uninstall").inputValue(), "ask")
  await btn("Continue").click()
  const en = p.getByRole("dialog", { name: "Uninstall not confirmed" })
  await en.waitFor()
  await btn("Check again").waitFor()
  await check()
  await snap("en-unconfirmed")
  await en.getByRole("button", { name: /Deep scan/ }).click()
  await p.getByRole("status").filter({ hasText: "Still listed · read-only" }).waitFor()
  assert.equal(await btn("Move to quarantine").count(), 0)
  assert.deepEqual(await calls("change_files"), [])
}
