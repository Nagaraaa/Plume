const assert = require("node:assert/strict")

// Use the same demo data, HTML, and Tauri mock as the French journey.
module.exports = async function englishPreview({ p, btn, check, snap }) {
  const language = async (code) => {
    await p.waitForFunction(
      (code) =>
        document.documentElement.lang === code &&
        JSON.parse(localStorage.getItem("prefs")).language === code &&
        window.nativeLanguage === code,
      code,
    )
  }
  const shot = async (name) => {
    await check()
    const text = await p.locator("#shell").innerText()
    assert.doesNotMatch(
      text,
      /\b(?:Réglages|Démarrage|Nettoyage|Quarantaine|Désinstaller|Déplaçables|Registre|Rechercher|Ciblée|Ajouts|Vérifier|Annuler|Dossier partagé|Éditeur|Taille)\b/,
    )
    await snap("en-" + name)
  }
  await p.setViewportSize({ width: 1216, height: 780 })
  // Upgrade a French profile created before languages could be selected.
  await p.evaluate(() =>
    localStorage.setItem(
      "prefs",
      JSON.stringify({
        theme: "dark",
        dense: false,
        ignored: ["c:\\keep\\data"],
        mode: "standard",
      }),
    ),
  )
  await p.reload()
  await btn("Réglages").click()
  await language("fr")
  await snap("langue")
  assert.equal(await btn("Français").getAttribute("aria-pressed"), "true")
  await p.evaluate(() => {
    window.simulate = "language-error"
  })
  await btn("English").click()
  await p.getByText("Impossible de changer de langue.").waitFor()
  await language("fr")
  await p.evaluate(() => {
    window.simulate = null
  })
  await btn("English").click()
  await language("en")
  await btn("Settings").waitFor()
  assert.equal(await btn("English").getAttribute("aria-pressed"), "true")
  await shot("settings")
  assert.equal(await p.getByRole("switch", { name: "Scan automatically after uninstall" }).count(), 0)
  await p.reload()
  await language("en")
  assert.deepEqual(await p.evaluate(() => JSON.parse(localStorage.getItem("prefs")).ignored), [
    "c:\\keep\\data",
  ])
  await btn("Details for Atlas Studio").click()
  await btn("Measure").click()
  await p.getByText("52 MB", { exact: true }).waitFor()
  await p.getByText("11/01/2026", { exact: true }).first().waitFor()
  await shot("details")
  await btn("Details for Atlas Studio").click({ button: "right" })
  await p.getByRole("menuitem", { name: "Uninstall options" }).click()
  await p.getByRole("dialog", { name: "Uninstall this app?" }).waitFor()
  await p.getByText(/cannot restore data/).waitFor()
  await shot("confirmation")
  await btn("Cancel").click()
  await p.evaluate(() => {
    window.sampleHistory = [
      { name: "Ivoire Mail 2.4", action: "Entrée retirée de Windows", date: "14/12/2026 10:15" },
      { name: "Polaris Music", action: "Entrée retirée de Windows", date: "13/12/2026 17:20" },
    ]
  })
  await btn("Leftovers").click()
  await btn("Leftovers").waitFor()
  await p.getByText("Ivoire Mail 2.4", { exact: true }).waitFor()
  assert.doesNotMatch(await p.locator("main").innerText(), /Entrée retirée de Windows/)
  await shot("cleanup")
  await btn("Tools").click()
  await btn("Files and caches").click()
  await btn("Scan").waitFor()
  await check()
  await btn("Leftovers").click()
  await p.getByText("Ivoire Mail 2.4", { exact: true }).waitFor()
  await p.locator("details.manual > summary").click()
  await p.getByLabel("App name").waitFor()
  await btn("Light theme").click()
  await btn("Tools").click()
  await btn("Track an installation").click()
  await p.getByRole("heading", { name: "See what changes during installation" }).waitFor()
  await p
    .getByText(
      "Start tracking before installation to compare files and registry entries afterward.",
      { exact: true },
    )
    .waitFor()
  await btn("Start tracking").click()
  await btn("Settings").click()
  await btn("Français").click()
  await language("fr")
  await p.getByRole("button", { name: /Suivi en cours/ }).click()
  await btn("Comparer").waitFor()
  await btn("Réglages").click()
  await btn("English").click()
  await language("en")
  await p.getByRole("button", { name: /Tracking in progress/ }).click()
  await p.getByRole("heading", { name: "Install the app" }).waitFor()
  await p
    .getByText("Keep Plume open and click Compare when the installation finishes.", { exact: true })
    .waitFor()
  await btn("Compare").click()
  await p.getByText("boreal.exe", { exact: true }).waitFor()
  await shot("tracking")
  assert.equal(
    await btn("Verify additions").getAttribute("title"),
    "Check which paths still exist after uninstalling the app.",
  )
  await btn("Verify additions").click()
  await btn("Still present").click()
  assert.equal(await btn("Copy path").count(), 1)
  await btn("Tools").click()
  await btn("Startup").click()
  await p.getByText("Boreal Notes", { exact: true }).waitFor()
  await shot("startup")
  await btn("Tools").click()
  await btn("Task Manager").waitFor()
  await shot("tools")
  await btn("Recovery").click()
  await p.getByText("Nothing to restore").waitFor()
  await shot("quarantine")
  await p.evaluate(() => {
    window.sampleHistory = [
      { name: "Réglages", action: "Redémarrage demandé", date: "14/12/2026 10:15" },
    ]
  })
  await btn("History").click()
  await p.getByText("12/14/2026 10:15").waitFor()
  assert.equal(await p.locator("main b").innerText(), "Réglages")
  assert.doesNotMatch(await p.locator("main").innerText(), /Redémarrage/)
  await btn("Apps").click()
  await btn("Details for Boreal Notes").click()
  await p.evaluate(() => {
    window.simulate = "success"
  })
  await btn("Uninstall").click()
  const done = p.getByRole("dialog", { name: "Scan for leftovers", exact: true })
  const option = (name) => done.getByRole("button", { name })
  await option("Later").waitFor()
  const normal = done.getByRole("radio", { name: "Normal" })
  const advanced = done.getByRole("radio", { name: "Advanced" })
  assert(await normal.isChecked())
  assert(!(await advanced.isChecked()))
  await shot("uninstall-complete")
  const scans = () =>
    p.evaluate(() =>
      window.calls
        .filter((c) => c.cmd === "scan")
        .map(({ opt }) => [opt.id, opt.mode, opt.receipt]),
    )
  assert.deepEqual(await scans(), [])
  await option("Scan").click()
  const direct = p.locator(".directResults")
  await direct.getByText("No leftovers found").waitFor()
  assert.equal(await p.getByLabel("Scan mode").count(), 0)
  assert.deepEqual(await scans(), [["app1", "standard", "receipt-app1"]])
  assert.equal(await direct.locator(".directBar button.primary").innerText(), "Run advanced scan")
  assert.equal(await btn("Change mode").count(), 0)
  await btn("Finish").click()
  await btn("Details for Atlas Studio").waitFor()
  await btn("Leftovers").click()
  await p.getByRole("button", { name: /^Boreal Notes .*Scan$/ }).click()
  const resume = p.getByRole("dialog", { name: "Scan for leftovers", exact: true })
  await advanced.check()
  await resume.getByRole("button", { name: "Scan", exact: true }).click()
  await direct.waitFor()
  await btn("Details").click()
  await btn("More options").first().waitFor()
  assert.equal(await direct.count(), 0)
  assert.equal(await p.getByLabel("Scan mode").inputValue(), "deep")
  await p.getByLabel("Scan mode").selectOption("force")
  await btn("Available").waitFor()
  assert.deepEqual(await scans(), [
    ["app1", "standard", "receipt-app1"],
    ["app1", "deep", "receipt-app1"],
    ["app1", "force", "receipt-app1"],
  ])
  await p.setViewportSize({ width: 930, height: 620 })
  await shot("leftovers")
  await p.locator(".keptItems:not([open]) summary").click()
  assert.equal(await p.getByRole("img", { name: "Kept" }).count(), 2)
  assert(await btn("Remove selected").isDisabled())
  await btn("Settings").click()
  await check()
  await btn("Français").click()
  await language("fr")
  await btn("Réglages").waitFor()
  await btn("Résidus").click()
  await p.locator(".keptItems:not([open]) summary").click()
  await p.getByText("Association partagée", { exact: true }).waitFor()
  await p.getByLabel("Mode de recherche").waitFor()
  assert.equal(await p.getByRole("img", { name: "Conservé" }).count(), 2)
  assert.equal(
    await p.evaluate(() => window.calls.filter((c) => c.cmd === "uninstall").length),
    1,
  )

  // Old automatic preferences never skip the picker.
  await p.evaluate(() =>
    localStorage.setItem("prefs", JSON.stringify({ language: "en", theme: "light", after: true })),
  )
  await p.reload()
  await language("en")
  await btn("Details for Boreal Notes").click()
  await p.evaluate(() => {
    window.simulate = "success"
    window.directDemo = true
  })
  await btn("Uninstall").click()
  await done.waitFor()
  assert.deepEqual(await scans(), [])
  await option("Scan").click()
  await direct.getByText("No leftovers found").waitFor()
  assert.equal(await done.count(), 0)
  assert.deepEqual(await scans(), [["app1", "standard", "receipt-app1"]])
  await btn("Scan again · F5").waitFor()
  await btn("Run advanced scan").click()
  await direct.getByRole("heading", { name: /Files and folders/ }).waitFor()
  await direct.getByText(/^[0-9]+ items? kept$/).waitFor()
  await btn("Remove with Windows").waitFor()
  assert(await btn("Remove selected").isDisabled())
  await direct.locator(".directRow").getByRole("checkbox").first().click()
  assert(await btn("Remove selected").isEnabled())
  assert.deepEqual(await scans(), [
    ["app1", "standard", "receipt-app1"],
    ["app1", "deep", "receipt-app1"],
  ])
  await shot("direct-results")
  await direct.locator("details summary").click()
  assert.equal(await direct.locator("details").evaluate(el => el.open), true)
  await shot("direct-details")
  await btn("Finish").click()
  await btn("Details for Atlas Studio").waitFor()
  assert.equal(await p.evaluate(() => window.calls.some((c) => c.cmd === "change_files")), false)
  await btn("Settings").click()
  await btn("Français").click()
  await language("fr")
  await p.reload()
  await language("fr")
  await btn("Détails de Atlas Studio").waitFor()
}
