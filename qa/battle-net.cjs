const assert = require("node:assert/strict")

// Every IPC call stays in this page, including vendor launch, Windows probes and links.
module.exports = async function battleNet({ p, btn, check, snap }) {
  const calls = (cmd) =>
    p.evaluate((cmd) => window.calls.filter((c) => c.cmd === cmd).map((c) => c.opt), cmd)
  const dialog = p.getByRole("dialog")
  const setup = async (scenario = "normal", language = "fr") => {
    await p.evaluate((language) => {
      localStorage.setItem("prefs", JSON.stringify({ language, theme: "dark" }))
    }, language)
    await p.reload()
    await btn(
      language === "fr" ? "Détails de Boreal Notes" : "Details for Boreal Notes",
    ).waitFor()
    await p.evaluate((scenario) => {
      const [launcher, wow, classic] = [1, 4, 7].map((i) => window.apps[i])
      for (const [app, blizzard, name, uid] of [
        [launcher, "launcher", "Battle.net", "battle.net"],
        [wow, "wow", "World of Warcraft", "wow"],
        [classic, "classicEra", "World of Warcraft Classic Era", "wow_classic_era"],
      ]) {
        Object.assign(app, {
          id: "HKLM32:" + name,
          blizzard,
          name,
          publisher: "Blizzard Entertainment",
          key: "HKLM\\Software\\Demo\\" + name,
          location:
            "C:\\Program Files (x86)\\" + (app === launcher ? name : "World of Warcraft"),
          uninstall:
            '"C:\\ProgramData\\Battle.net\\Agent\\Blizzard Uninstaller.exe" --uid=' + uid,
          shared: undefined,
        })
      }
      wow.shared = classic.name
      classic.shared = wow.name
      if (scenario === "missing") {
        for (const app of [launcher, wow, classic])
          Object.assign(app, { protected: true, missing: true })
      }
      if (scenario === "other") {
        delete wow.blizzard
        wow.publisher = "Boreal"
      }
      const invoke = window.__TAURI_INTERNALS__.invoke
      window.__TAURI_INTERNALS__.invoke = async (cmd, opt) => {
        if (!["open_battle_net", "check_battle_net_game", "uninstall", "scan"].includes(cmd))
          return invoke(cmd, opt)
        window.calls.push({ cmd, opt })
        if (cmd === "open_battle_net") {
          if (scenario === "untrusted") throw "Ouverture refusée."
          return
        }
        if (cmd === "check_battle_net_game") {
          if (scenario === "error") throw "Lecture impossible."
          if (scenario === "replacement") wow.version = "9999"
          if (scenario === "inventory") window.failInventory = true
          return !window.apps.some((a) => a.id === opt.id)
        }
        if (cmd === "scan") return { hits: [], incomplete: [] }
        throw "Le désinstalleur a renvoyé le code 8."
      }
    }, scenario)
    await p.keyboard.press("F5")
    await btn(language === "fr" ? "Détails de Battle.net" : "Details for Battle.net").waitFor()
  }
  const game = async () => {
    await btn("Détails de World of Warcraft").click()
    await btn("Désinstaller").click()
  }
  await p.setViewportSize({ width: 930, height: 620 })
  await setup()
  await btn("Détails de Battle.net").click()
  await btn("Désinstaller").click()
  await dialog
    .getByRole("note")
    .getByText(/Pour retirer aussi/)
    .waitFor()
  await btn("Retirer Battle.net seul").waitFor()
  assert.deepEqual(await calls("uninstall"), [])
  await check()
  await snap("battle-net-ordre")
  await btn("WoW Classic Era").click()
  await dialog.getByText("World of Warcraft Classic Era", { exact: true }).waitFor()
  await dialog.getByText(/Ne le supprimez pas manuellement/).waitFor()
  assert.deepEqual(await calls("open_battle_net"), [])
  await check()
  await snap("battle-net-guide")
  await btn("Ouvrir Battle.net").click()
  await btn("Ouvrir Battle.net").waitFor({ state: "hidden" })
  const id = "HKLM32:World of Warcraft Classic Era"
  assert.deepEqual(await calls("open_battle_net"), [{ id }])
  await btn("Vérifier le retrait").click()
  await dialog.getByText(/Windows répertorie toujours ce jeu/).waitFor()
  await p.evaluate((id) => {
    window.apps.splice(
      window.apps.findIndex((a) => a.id === id),
      1,
    )
  }, id)
  await btn("Vérifier le retrait").click()
  await dialog.getByText(/Windows ne répertorie plus ce jeu/).waitFor()
  assert.deepEqual(await calls("check_battle_net_game"), [{ id }, { id }])
  assert.deepEqual(await calls("scan"), [])
  await check()
  await snap("battle-net-verification")
  await btn("Scanner").click()
  await p.waitForFunction(() => window.calls.some((c) => c.cmd === "scan"))
  const [scan] = await calls("scan")
  assert.equal(scan.query, "World of Warcraft Classic Era")
  assert(!scan.id && !scan.receipt && !scan.target && !scan.preview)
  for (const action of ["uninstall", "change_files", "recheck_uninstall", "tool"])
    assert.deepEqual(await calls(action), [])

  await setup()
  await btn("Détails de Battle.net").click()
  await btn("Désinstaller").click()
  await dialog.getByRole("checkbox", { name: "Créer un point de restauration" }).click()
  await btn("WoW").click()
  await btn("Ouvrir Battle.net").click()
  await dialog.getByText(/Point refusé pour le test/).waitFor()
  assert.deepEqual(await calls("open_battle_net"), [])
  assert.deepEqual(await calls("uninstall"), [])

  await setup()
  await btn("Détails de Battle.net").click()
  await btn("Désinstaller").click()
  await btn("Retirer Battle.net seul").click()
  await dialog
    .getByRole("alert")
    .filter({ hasText: /code 8/ })
    .waitFor()
  assert.deepEqual(await calls("uninstall"), [{ id: "HKLM32:Battle.net" }])
  assert.deepEqual(await calls("open_battle_net"), [])

  await setup()
  await game()
  await btn("Essayer avec Windows").click()
  await btn("Ouvrir Battle.net").waitFor()
  await dialog.getByText(/Blizzard exige/).waitFor()
  assert.equal(await btn("Essayer avec Windows").count(), 0)
  assert.deepEqual(await calls("uninstall"), [{ id: "HKLM32:World of Warcraft" }])
  assert.deepEqual(await calls("open_battle_net"), [])
  assert.deepEqual(await calls("scan"), [])
  await btn("Vérifier le retrait").click()
  await btn("Examiner sans supprimer").waitFor()
  await check()
  await snap("battle-net-refus")
  await btn("Examiner sans supprimer").click()
  await dialog.getByText(/Aucun élément ne pourra être supprimé/).waitFor()
  await btn("Retour au guide").click()
  await btn("Vérifier le retrait").click()
  await btn("Examiner sans supprimer").click()
  assert.deepEqual(await calls("recheck_uninstall"), [])
  assert.equal((await calls("check_battle_net_game")).length, 2)
  await btn("Scanner").click()
  await dialog.waitFor({ state: "hidden" })
  await p.waitForFunction(() => window.calls.some((c) => c.cmd === "scan"))
  const [preview] = await calls("scan")
  assert(preview.preview && preview.id === "HKLM32:World of Warcraft" && !preview.receipt)
  assert.deepEqual(await calls("change_files"), [])

  await setup()
  for (const name of ["Battle.net", "World of Warcraft"])
    await p.getByRole("checkbox", { name: "Sélectionner " + name, exact: true }).click()
  await btn("Désinstaller").click()
  assert.deepEqual(await dialog.locator(".dialogList b").allTextContents(), [
    "World of Warcraft",
    "Battle.net",
  ])
  await btn("Continuer").click()
  await dialog.getByText(/Désinstallez ce jeu dans Battle.net/).waitFor()
  assert.deepEqual(await calls("uninstall"), [{ id: "HKLM32:World of Warcraft" }])
  assert.deepEqual(await calls("change_files"), [])

  await setup("other")
  await game()
  await dialog
    .getByRole("alert")
    .filter({ hasText: /code 8/ })
    .waitFor()
  assert.equal(await btn("Ouvrir Battle.net").count(), 0)
  assert.equal(await btn("Obtenir Battle.net").count(), 0)
  await setup("untrusted")
  await game()
  await btn("Ouvrir Battle.net").click()
  await btn("Obtenir Battle.net").waitFor()
  assert.deepEqual(await calls("tool"), [])
  await check()
  await snap("battle-net-indisponible")
  await btn("Obtenir Battle.net").click()
  assert.deepEqual(await calls("tool"), [{ id: "battle-net-fr" }])
  assert.deepEqual(await calls("uninstall"), [])

  for (const scenario of ["replacement", "error", "inventory"]) {
    await setup(scenario)
    await game()
    await btn("Vérifier le retrait").click()
    await dialog
      .getByRole("status")
      .filter({
        hasText: scenario === "replacement" ? /liste a changé/ : /Impossible de vérifier/,
      })
      .waitFor()
    assert.equal(await btn("Scanner").count(), 0)
    assert.deepEqual(await calls("change_files"), [])
  }

  await setup("missing", "en")
  await btn("Details for World of Warcraft").click()
  await btn("Uninstall with Battle.net").click()
  await btn("Get Battle.net").waitFor()
  assert.equal(await btn("Try with Windows").count(), 0)
  await check()
  await snap("battle-net-guide-en")
  await btn("Get Battle.net").click()
  assert.deepEqual(await calls("tool"), [{ id: "battle-net-en" }])
  assert.deepEqual(await calls("open_battle_net"), [])
  assert.deepEqual(await calls("uninstall"), [])
  assert.deepEqual(await calls("change_files"), [])
}
