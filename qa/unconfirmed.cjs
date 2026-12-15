const assert = require("node:assert/strict")

module.exports = async function unconfirmedPreview({ p, btn, check, snap }) {
  const calls = (cmd) =>
    p.evaluate((cmd) => window.calls.filter((c) => c.cmd === cmd).map((c) => c.opt), cmd)
  const reset = async (after = "prompt") => {
    await p.evaluate(
      (after) =>
        localStorage.setItem("prefs", JSON.stringify({ language: "fr", theme: "dark", after })),
      after,
    )
    await p.reload()
    await btn("Détails de Boreal Notes").waitFor()
    assert.equal(await p.evaluate(() => "after" in JSON.parse(localStorage.getItem("prefs"))), false)
  }
  const start = async (scenario, after) => {
    await reset(after)
    await p.evaluate((s) => {
      window.simulate = s
      window.failWindowCheck = true
    }, scenario)
    await btn("Détails de Boreal Notes").click()
    await btn("Désinstaller").click()
    await p.waitForFunction(() => window.calls.some((c) => c.cmd === "uninstall"))
    assert.equal(await p.getByLabel("Résidus après désinstallation").count(), 0)
    assert.equal(await btn("Continuer").count(), 0)
  }
  const waiting = p.getByRole("dialog", { name: "Désinstallation non confirmée" })
  const recheck = btn("Vérifier à nouveau")
  const complete = p.getByRole("dialog", { name: "Rechercher les résidus", exact: true })
  const choose = async (dialog, mode = "Normal", action = "Scanner") => {
    await dialog.waitFor()
    const before = await calls("scan")
    const normal = dialog.getByRole("radio", { name: "Normal", exact: true })
    assert(await normal.isChecked())
    assert.equal(await dialog.getByRole("radio").count(), 2)
    if (mode !== "Normal") await dialog.getByRole("radio", { name: mode, exact: true }).check()
    assert.deepEqual(await calls("scan"), before)
    await dialog.getByRole("button", { name: action, exact: true }).click()
  }
  const removed = p.getByRole("status").filter({ hasText: "Désinstallation terminée" })
  await p.setViewportSize({ width: 930, height: 620 })
  await start("present")
  await waiting.waitFor()
  await recheck.waitFor()
  assert.equal((await calls("plugin:window|request_user_attention")).length, 1)
  assert.deepEqual(await calls("scan"), [])
  await check()
  await snap("non-confirmee")
  await choose(waiting)
  const preview = p.getByRole("status").filter({ hasText: "Application toujours répertoriée · suppression bloquée" })
  await preview.waitFor()
  const mode = p.getByLabel("Mode de recherche")
  assert.equal(await mode.locator("option[value=force]").count(), 0)
  assert.equal(await btn("Mettre en quarantaine").count(), 0)
  assert.equal(await btn("Supprimer la sélection").count(), 0)
  assert.equal(await p.getByRole("checkbox").count(), 0)
  await check()
  await snap("apercu-lecture")
  await p.locator(".findingResults .findingMore").first().click()
  const menu = p.locator(".findingMenu")
  assert.equal(await menu.locator(".findingReason").innerText(), "Désinstallation non confirmée")
  assert.deepEqual(await menu.getByRole("menuitem").allTextContents(), ["Copier le chemin"])
  await p.keyboard.press("Escape")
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
  await waiting.getByText(/Windows la répertorie toujours/).waitFor()
  const probes = await calls("recheck_uninstall")
  assert(
    probes.length >= 1 && probes.every((p) => p.id === "app1" && p.pending === "trial-app1"),
  )
  await btn("Plus tard").click()
  await btn("Résidus").click()
  const review = p.getByRole("button", { name: /Boreal Notes.*Examiner/ })
  await review.click()
  await recheck.waitFor()
  await p.evaluate(() => {
    window.recheck = "success"
  })
  await recheck.click()
  await complete.waitFor()
  assert.deepEqual(await calls("scan"), scans)
  await choose(complete, "Avancé")
  await removed.waitFor()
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
  await btn("Résidus").click()
  await review.waitFor()
  await check()
  await snap("reprise-non-confirmee")
  await review.click()
  await waiting.waitFor()
  assert.equal(await recheck.count(), 0)
  await choose(waiting, "Avancé")
  await preview.waitFor()
  const [history] = await calls("scan")
  assert(history.preview && !history.receipt)
  assert.deepEqual(await calls("uninstall"), [])
  assert.deepEqual(await calls("change_files"), [])

  // The first recheck still reports a live install. Polling confirms its later
  // removal without a second uninstall or an unsolicited scan.
  await start("present")
  await waiting.waitFor()
  await recheck.click()
  await waiting.getByText(/Windows la répertorie toujours/).waitFor()
  await p.evaluate(() => {
    window.recheck = "success"
  })
  await complete.waitFor()
  assert.equal((await calls("uninstall")).length, 1)
  assert.deepEqual(await calls("scan"), [])
  await choose(complete, "Avancé")
  await removed.waitFor()
  await p.locator(".directResults").getByRole("button", { name: "Terminer" }).waitFor()
  const [delayed] = await calls("scan")
  assert.equal(delayed.receipt, "receipt-app1")
  assert.equal(delayed.mode, "deep")
  assert.deepEqual(await calls("change_files"), [])

  // Both legacy settings still require an explicit scan after verification.
  for (const [after, manualCheck] of [["ask", false], ["auto", true]]) {
    await start("present", after)
    await waiting.waitFor()
    assert.deepEqual(await calls("scan"), [])
    await p.evaluate(() => {
      window.recheck = "success"
    })
    if (manualCheck) await recheck.click()
    await complete.waitFor()
    assert.deepEqual(await calls("scan"), [])
    await choose(complete)
    await removed.waitFor()
    const finish = p.locator(".directResults").getByRole("button", { name: "Terminer" })
    await finish.waitFor()
    assert.equal(await p.getByRole("dialog").count(), 0)
    assert.deepEqual(
      (await calls("scan")).map((s) => [s.id, s.mode, s.receipt]),
      [["app1", "standard", "receipt-app1"]],
    )
    await finish.click()
    await btn("Détails de Atlas Studio").waitFor()
    assert.equal((await calls("uninstall")).length, 1)
    assert.deepEqual(await calls("change_files"), [])
  }

  await start("success")
  await complete.waitFor()
  await btn("Plus tard").click()
  assert.deepEqual(await calls("scan"), [])
  await start("restart")
  await p.getByText(/Redémarrage demandé/).waitFor()
  assert.equal(await recheck.count(), 0)
  assert.deepEqual(await calls("scan"), [])

  // Windows may stop listing the program after Plume has closed.
  await reset()
  await p.evaluate(() => {
    window.sampleHistory = [
      { name: "Logi Options+", date: "14/12/2026 10:15", action: "Entrée toujours présente" },
    ]
  })
  await btn("Résidus").click()
  await p.getByRole("button", { name: /Logi Options\+.*Analyser/ }).click()
  await choose(complete, "Avancé")
  await p.waitForFunction(() => window.calls.some((c) => c.cmd === "scan"))
  const [suggestion] = await calls("scan")
  assert.equal(suggestion.query, "Logi Options+")
  assert(!suggestion.receipt && !suggestion.id)
  assert.deepEqual(await calls("change_files"), [])
  assert.deepEqual(await calls("uninstall"), [])
  await p.evaluate(() =>
    localStorage.setItem("prefs", JSON.stringify({ language: "en", theme: "light" })),
  )
  await p.reload()
  await p.evaluate(() => {
    window.simulate = "present"
  })
  await btn("Details for Boreal Notes").click()
  await btn("Uninstall").click()
  assert.equal(await p.getByLabel("Leftovers after uninstall").count(), 0)
  const en = p.getByRole("dialog", { name: "Uninstall not confirmed" })
  await en.waitFor()
  await btn("Check again").waitFor()
  await check()
  await snap("en-unconfirmed")
  assert.deepEqual(await calls("scan"), [])
  await choose(en, "Advanced", "Scan")
  await p.getByRole("status").filter({ hasText: "Still listed · removal unavailable" }).waitFor()
  assert.equal(await btn("Move to quarantine").count(), 0)
  assert.equal(await btn("Remove selected").count(), 0)
  assert.deepEqual((await calls("scan")).map((s) => [s.mode, s.preview]), [["deep", true]])
  assert.deepEqual(await calls("change_files"), [])
}
