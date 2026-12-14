const assert = require("node:assert/strict")

module.exports = async function residuePreview({ p, btn, check, snap }) {
  // Start with the implicit default saved by older versions.
  await p.evaluate(() => {
    localStorage.setItem("prefs", JSON.stringify({ language: "fr", theme: "dark", after: true }))
  })
  await p.reload()
  await btn("Nettoyage").click()
  await p.getByLabel("Nom de l’application").fill("StudioPlume")
  await btn("Rechercher").click()
  await btn("Retour").waitFor()
  await btn("Applications").click()
  await p.evaluate(() => {
    window.simulate = "success"
    window.calls = []
  })
  const deep = p.getByRole("dialog").getByRole("button", { name: /^Recherche approfondie/ })
  const commands = () => p.evaluate(() =>
    window.calls.filter((c) => ["uninstall", "scan", "change_files"].includes(c.cmd)))
  await btn("Détails de Boreal Notes").click()
  await btn("Désinstaller").click()
  await btn("Continuer").click()
  await btn("Plus tard").click()
  await btn("Nettoyage").click()
  const recent = p.getByRole("button", { name: /^Boreal Notes .*Analyser$/ })
  await recent.click()
  assert.deepEqual((await commands()).map((c) => c.cmd), ["uninstall"])
  await deep.click()
  await p.getByRole("status").filter({ hasText: "Entrée retirée de Windows" }).waitFor()
  const session = await commands()
  assert.deepEqual(session.map((c) => c.cmd), ["uninstall", "scan"])
  assert.equal(session[1].opt.mode, "deep")
  assert.equal(session[1].opt.id, "app1")
  assert.equal(session[1].opt.receipt, "receipt-app1")
  await check()
  await snap("reprise-session")
  await btn("Retour").click()
  await recent.waitFor()

  // Only the journal survives a restart. No live receipt or uninstaller is available.
  await p.reload()
  const name = "PolarisNotes 3.12.4-127"
  await p.evaluate((name) => {
    window.sampleHistory = [{ name, action: "Entrée retirée de Windows", date: "14/12/2026 10:15" }]
  }, name)
  await btn("Nettoyage").click()
  await p.getByRole("button", { name: /^PolarisNotes .*Par nom$/ }).click()
  await p.getByText(/Recherche par nom/).waitFor()
  await check()
  await snap("reprise-nom")
  assert.deepEqual(await commands(), [])
  await deep.click()
  await p.getByText("Résultats en lecture seule").waitFor()
  assert(await btn("Mettre en quarantaine").isDisabled())
  assert.equal(await btn("Recherche approfondie").count(), 0)
  const history = await commands()
  assert.deepEqual(history.map((c) => c.cmd), ["scan"])
  assert.equal(history[0].opt.id, null)
  assert.equal(history[0].opt.query, name)
  assert.equal(history[0].opt.mode, "deep")
  assert(!history[0].opt.receipt)
  await check()
}
