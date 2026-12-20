const assert = require("node:assert/strict")

// Keep all publisher actions inside the preview page. No launcher, folder,
// browser link, uninstall command or registry probe reaches Windows.
module.exports = async function vendorGuides({ p, btn, check, snap }) {
  const dialog = p.getByRole("dialog")
  const calls = (cmd) =>
    p.evaluate((cmd) => window.calls.filter((c) => c.cmd === cmd).map((c) => c.opt), cmd)
  const ea = "EA app"
  const ubi = "Ubisoft Connect"
  const suite = "Adobe Creative Cloud"
  const photoshop = "Adobe Photoshop 2025"
  const vanguard = "Riot Vanguard"
  const id = (name) => "HKLM32:" + name
  const page = async (language = "fr", scenario = "") => {
    await p.evaluate((language) => {
      localStorage.setItem("prefs", JSON.stringify({ language, theme: "dark" }))
    }, language)
    await p.reload()
    await btn(language === "fr" ? "Détails de Boreal Notes" : "Details for Boreal Notes").waitFor()
    await p.evaluate(({ scenario, products }) => {
      for (const [i, [name, publisher]] of products.entries()) {
        const app = window.apps[[1, 4, 7, 8, 9, 11, 12, 13][i]]
        Object.assign(app, {
          id: "HKLM32:" + name,
          name,
          kind: "EXE",
          publisher,
          protected: scenario === "protected" && i === 1,
          shared: undefined,
          location: "C:\\Program Files\\" + name,
          uninstall: '"C:\\Program Files\\' + name + '\\unins.exe"',
          key: "HKLM\\Software\\Demo\\" + name,
        })
      }
      const invoke = window.__TAURI_INTERNALS__.invoke
      window.__TAURI_INTERNALS__.invoke = async (cmd, opt) => {
        if (!["uninstall", "show_ubisoft_saves", "check_external_removal", "scan"].includes(cmd))
          return invoke(cmd, opt)
        window.calls.push({ cmd, opt })
        if (cmd === "show_ubisoft_saves") {
          if (scenario === "protected") throw "Ouverture refusée."
          return
        }
        if (cmd === "uninstall" && scenario.startsWith("exit-")) {
          const index = window.apps.findIndex((a) => a.id === opt.id)
          if (index < 0) throw "Application introuvable."
          const [original] = window.apps.splice(index, 1)
          if (scenario === "exit-inventory") window.failInventory = true
          if (scenario === "exit-replaced") window.apps.push({ ...original, version: "9999" })
          if (scenario === "exit-renamed")
            window.apps.push({ ...original, name: "Vanguard", id: original.id + "-new" })
          if (scenario === "exit-error") throw "Accès refusé."
          if (scenario === "exit-cancel") throw "Désinstallation annulée."
          throw "Le désinstalleur a renvoyé le code 21."
        }
        if (cmd === "uninstall") throw "Le désinstalleur a renvoyé le code 42."
        if (cmd === "check_external_removal") {
          const current = window.apps.find((a) => a.id === opt.id)
          if (scenario === "replacement") current.version = "9999"
          return !current
        }
        return {
          hits: [{
            id: "locked",
            name: opt.query,
            path: "C:\\Program Files\\" + opt.query,
            category: "Dossier",
            note: "Nom seul · lecture seule",
            movable: false,
            bytes: 42,
          }],
          incomplete: [],
        }
      }
    }, {
      scenario,
      products: [
        [ea, "Electronic Arts, Inc."],
        [ubi, scenario === "other" ? "Boreal" : "Ubisoft Entertainment"],
        [suite, "Adobe Inc."],
        [photoshop, "Adobe Inc."],
        [vanguard, "Riot Games, Inc."],
        ["VALORANT", "Riot Games, Inc."],
        ["Adobe Illustrator 2025", "Boreal"],
        ["League of Legends", "Boreal"],
      ],
    })
    await p.keyboard.press("F5")
    await btn(language === "fr" ? "Détails de EA app" : "Details for EA app").waitFor()
  }
  async function ask(name, en = false) {
    await btn((en ? "Details for " : "Détails de ") + name).click()
    await btn(en ? "Uninstall" : "Désinstaller").click()
  }
  async function capture(name) {
    await check()
    await snap("vendor-" + name)
  }
  async function filtered(name, en = false) {
    await btn(en ? "Show all" : "Tout afficher").waitFor()
    await btn((en ? "Details for " : "Détails de ") + name).waitFor()
    const list = p.locator(".browser")
    assert.equal(await list.getByRole("button", { name: /^(Détails de |Details for )/ }).count(), 1)
    assert.equal(await list.getByRole("checkbox", { checked: true }).count(), 0)
    assert.equal(await list.locator(".inspector").count(), 0)
    assert.deepEqual(await calls("uninstall"), [])
    assert.deepEqual(await calls("change_files"), [])
  }
  await p.setViewportSize({ width: 930, height: 620 })
  await page()
  await ask(ea)
  await dialog.getByText(/Les jeux qui dépendent/).waitFor()
  await btn("Retirer un jeu").click()
  await dialog.getByText(/Gérer → Désinstaller/).waitFor()
  await capture("ea")
  await btn("Essayer avec Windows").click()
  await btn("Guide EA").click()
  assert.deepEqual(await calls("tool"), [{ id: "programs" }, { id: "ea-app" }])
  assert.deepEqual(await calls("uninstall"), [])
  await btn("Désinstaller EA app").click()
  await dialog.getByRole("alert").filter({ hasText: /code 42/ }).waitFor()
  await btn("Programmes Windows").click()
  assert.deepEqual((await calls("tool")).at(-1), { id: "programs" })
  assert.deepEqual(await calls("uninstall"), [{ id: id(ea) }])
  await btn("Vérifier à nouveau").click()
  await dialog.getByText(/Windows la répertorie toujours/).waitFor()
  await dialog.getByRole("alert").waitFor({ state: "hidden" })
  assert.deepEqual(await calls("scan"), [])
  await p.evaluate((id) => {
    window.apps.splice(window.apps.findIndex((a) => a.id === id), 1)
  }, id(ea))
  await btn("Vérifier à nouveau").click()
  await dialog.getByText(/Windows ne répertorie plus cette application/).waitFor()
  assert.deepEqual(await calls("check_external_removal"), [{ id: id(ea) }, { id: id(ea) }])
  assert.deepEqual(await calls("scan"), [])
  assert.equal(await dialog.getByText("Désinstallation terminée").count(), 0)
  await dialog.getByRole("radio", { name: "Avancé" }).check()
  await btn("Scanner").click()
  const mode = p.getByLabel("Mode de recherche")
  await p.locator(".results details.keptItems").waitFor()
  assert.equal(await mode.inputValue(), "deep")
  assert.equal(await mode.locator("option[value=force]").count(), 0)
  assert.equal(await p.getByRole("checkbox", { name: /Tout sélectionner/ }).count(), 0)
  assert.equal(await btn("Supprimer la sélection").count(), 0)
  const scans = await calls("scan")
  assert.equal(scans.length, 1)
  assert.equal(scans[0].query, ea)
  assert(!scans[0].id && !scans[0].receipt && !scans[0].preview && !scans[0].target)
  for (const cmd of ["change_files", "recheck_uninstall"]) assert.deepEqual(await calls(cmd), [])

  await page()
  await ask(ubi)
  await dialog.getByText(/vos jeux et vos sauvegardes locales/).waitFor()
  await btn("Voir les sauvegardes").click()
  assert.deepEqual(await calls("show_ubisoft_saves"), [{ id: id(ubi) }])
  assert.equal(await dialog.getByRole("alert").count(), 0)
  await capture("ubisoft")
  await btn("Guide Ubisoft").click()
  assert.deepEqual(await calls("tool"), [{ id: "ubisoft-connect" }])
  assert.deepEqual(await calls("uninstall"), [])

  await page("en", "protected")
  await btn("Details for " + ubi).click()
  await btn("Uninstall help").click()
  await dialog.getByText(/copy your saves outside/).waitFor()
  await btn("Show local saves").click()
  await dialog.getByRole("alert").filter({ hasText: /Can’t locate the saves folder/ }).waitFor()
  assert.deepEqual(await calls("show_ubisoft_saves"), [{ id: id(ubi) }])
  assert.deepEqual(await calls("uninstall"), [])
  assert.deepEqual(await calls("tool"), [])
  await capture("ubisoft-protected-en")

  await page("en")
  await ask(suite, true)
  await dialog.getByText(/before Creative Cloud/).waitFor()
  await capture("adobe-en")
  await btn("Adobe guide").click()
  await btn("View apps (1)").click()
  await filtered(photoshop, true)
  await ask(photoshop, true)
  await dialog.getByText(/select Keep/).waitFor()
  await btn("Adobe guide").click()
  assert.deepEqual(await calls("tool"), [{ id: "adobe-creative-cloud" }, { id: "adobe-apps" }])
  await btn("Continue").click()
  await dialog.getByText(/open the app’s … menu/).waitFor()
  assert.deepEqual(await calls("uninstall"), [{ id: id(photoshop) }])

  await page()
  await ask(vanguard)
  await dialog.getByText(/VALORANT a besoin de Vanguard/).waitFor()
  await capture("vanguard")
  await btn("Guide Riot").click()
  await btn("Voir les jeux (1)").click()
  await filtered("VALORANT")
  assert.deepEqual(await calls("tool"), [{ id: "riot-vanguard" }])

  // A nonzero exit can still remove the registration. This is not a receipt.
  for (const en of [false, true]) {
    await page(en ? "en" : "fr", "exit-gone")
    await ask(vanguard, en)
    await btn(en ? "Continue" : "Continuer").click()
    await dialog.getByText(en ? /Windows no longer lists this app/ : /Windows ne répertorie plus cette application/).waitFor()
    await dialog.getByRole("alert").filter({ hasText: /code 21/ }).waitFor()
    assert.equal(await dialog.getByText(/Désinstallation terminée|Uninstall complete/).count(), 0)
    assert.equal(await btn(en ? "Check again" : "Vérifier à nouveau").count(), 0)
    assert.deepEqual(await calls("scan"), [])
    if (!en) await capture("vanguard-code-21")
    await btn(en ? "Scan" : "Scanner").click()
    await p.locator(".results details.keptItems").waitFor()
    const scans = await calls("scan")
    assert.equal(scans.length, 1)
    const [scan] = scans
    assert.equal(scan.query, vanguard)
    assert.equal(scan.mode, "standard")
    assert(!scan.id && !scan.receipt && !scan.preview && !scan.target && !scan.source)
    assert.equal(await btn(en ? "Remove selected" : "Supprimer la sélection").count(), 0)
    for (const cmd of ["change_files", "recheck_uninstall", "check_external_removal"])
      assert.deepEqual(await calls(cmd), [])
  }
  for (const scenario of ["inventory", "replaced", "renamed", "error", "cancel", "batch"]) {
    await page("fr", "exit-" + scenario)
    if (scenario === "batch") {
      for (const name of [vanguard, "Zéphyr"])
        await p.getByRole("checkbox", { name: "Sélectionner " + name, exact: true }).click()
      await btn("Désinstaller").click()
    } else await ask(vanguard)
    await btn("Continuer").click()
    if (scenario === "cancel") {
      await btn("Détails de " + vanguard).waitFor({ state: "hidden" })
      assert.equal(await dialog.count(), 0)
    } else await p.getByRole("dialog", { name: "Résultat" }).waitFor()
    assert.deepEqual(await calls("uninstall"), [{ id: id(vanguard) }])
    assert.equal(await btn("Scanner").count(), 0)
    for (const cmd of ["scan", "change_files", "recheck_uninstall", "check_external_removal"])
      assert.deepEqual(await calls(cmd), [])
  }

  await page("fr", "replacement")
  await ask(vanguard)
  await btn("Continuer").click()
  await dialog.getByText(/Avancé → Désinstaller Vanguard/).waitFor()
  await btn("Vérifier à nouveau").click()
  await dialog.getByRole("alert").filter({ hasText: /La liste a changé/ }).waitFor()
  assert.deepEqual(await calls("check_external_removal"), [{ id: id(vanguard) }])
  for (const cmd of ["scan", "change_files", "recheck_uninstall"]) assert.deepEqual(await calls(cmd), [])

  await page("fr", "other")
  await ask(ubi)
  await dialog.getByRole("alert").filter({ hasText: /code 42/ }).waitFor()
  for (const label of ["Voir les sauvegardes", "Guide Ubisoft", "Vérifier à nouveau"])
    assert.equal(await btn(label).count(), 0)
  for (const cmd of ["show_ubisoft_saves", "check_external_removal", "tool", "change_files"])
    assert.deepEqual(await calls(cmd), [])
}
