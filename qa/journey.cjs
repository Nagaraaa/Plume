// Historical 0.11.0 / 0.12.0 comparison. Use qa/removal-flow.cjs for the current picker.
// Replay only with the matching archived frontend for each version.
// node qa/journey.cjs before qa/output/journey/before
// node qa/journey.cjs after qa/output/journey/after-29801dbf
// node qa/journey.cjs after qa/output/journey/after-29801dbf mixed
// node qa/journey.cjs after qa/output/journey/after-29801dbf mixed-denied
// node qa/journey.cjs after qa/output/journey/after-29801dbf details
// Append one or more scenario names to isolate a run without replacing report.json.
// Both runs are fully offline. Native confirmations are modeled, never clicked.
// The compiler's dist/ output and all screenshots stay under the project tree.
const { chromium } = require("playwright")
const assert = require("node:assert/strict")
const fs = require("node:fs")
const path = require("node:path")
const { createHash } = require("node:crypto")

const variant = process.argv[2] || "after"
assert(["before", "after"].includes(variant))
const before = variant === "before"
const root = path.resolve(
  __dirname,
  "..",
  process.argv[3] || (before ? "qa/output/journey/before" : "qa/output/journey/after-29801dbf"),
)
const out = path.resolve(__dirname, "output/journey", variant + "-results")
fs.mkdirSync(out, { recursive: true })
const delays = { uninstall: 300, scan: 300, change_files: 150 }
const scenarios = ["normal", "empty", "denied", "subset", "cancel"]
const selected = process.argv.slice(4)
assert(
  selected.every(
    (id) =>
      scenarios.includes(id) || (!before && ["mixed", "mixed-denied", "details"].includes(id)),
  ),
  "Unknown scenario",
)
const name = "Boreal Notes"
const locked = "HKCU\\Software\\Classes\\BorealNotes.txt"
const buildId = createHash("sha256")
  .update(fs.readFileSync(path.join(root, "index.html")))
  .digest("hex")

// This function runs inside the browser, before loading a single app module.
function mock({ scenario, delays, name, locked, before }) {
  // Skip first-run onboarding. Keep the version's default post-uninstall behavior.
  localStorage.setItem("prefs", JSON.stringify({ language: "fr", theme: "dark" }))
  const app = {
    id: "app1",
    kind: "EXE",
    name,
    publisher: "Boreal",
    version: "1.1.0",
    scope: "PC",
    when: "2026-10-02",
    bytes: 65 * 1048576,
    location: "C:\\Program Files\\Boreal Notes",
    uninstall: "C:\\Program Files\\Boreal Notes\\unins.exe",
    key: "HKLM\\Software\\Demo\\Boreal Notes",
    family: "",
    protected: false,
    icon: "",
  }
  const neighbor = {
    ...app,
    id: "app0",
    name: "Atlas Studio",
    publisher: "Atlas Labs",
    location: "C:\\Program Files\\Atlas Studio",
    key: "HKLM\\Software\\Demo\\Atlas Studio",
    uninstall: "C:\\Program Files\\Atlas Studio\\unins.exe",
  }
  const folder = {
    id: "folder",
    category: "Dossier",
    name,
    path: "C:\\Profil\\AppData\\Local\\Boreal Notes",
    bytes: 14512977,
    movable: true,
    partial: false,
    note: "Nom exact · peut contenir des données personnelles",
  }
  const key = {
    id: "key",
    category: "Registre",
    name,
    path: "HKCU\\Software\\Boreal Notes",
    bytes: 0,
    movable: true,
    partial: false,
    note: "Clé utilisateur · renommage réversible",
  }
  const system = {
    ...folder,
    id: "machine",
    systemBin: true,
    reviewed: true,
    bytes: 0,
    path: app.location,
    note: "Corbeille Windows · autorisation possible",
  }
  const shared = {
    ...key,
    id: "locked",
    path: locked,
    movable: false,
    note: "2 valeurs · lecture seule",
  }
  const hits =
    scenario === "empty"
      ? []
      : scenario === "denied"
        ? [shared, system]
        : [shared, folder, key]
  // Deliberately interleave a protected folder and ambiguous matches with valid
  // rows. A batch action must send only the two ordinary identifiers.
  if (scenario.startsWith("mixed")) {
    hits.unshift(
      system,
      { ...folder, id: "partial", partial: true, path: "C:\\Profil\\Local\\Boreal Notes" },
      { ...key, id: "unknown", path: "HKCU\\Software\\Boreal Notes Shared" },
    )
  }
  const receipt = "receipt-app1"
  let gone = false
  let scanned = false
  const report = (window.report = { commands: [], clicks: [], violations: [], removed: [] })
  document.addEventListener(
    "click",
    (event) => {
      if (!event.isTrusted) return
      const node = event.target.closest("button,[role=checkbox]") || event.target
      report.clicks.push({
        label: node.getAttribute("aria-label") || node.innerText || node.title,
        at: performance.now(),
      })
    },
    true,
  )
  function check(condition, reason) {
    if (!condition) {
      report.violations.push(reason)
      throw Error(reason)
    }
  }
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
    invoke: async (cmd, opt = {}) => {
      if (cmd in delays) {
        const call = { cmd, opt: structuredClone(opt), start: performance.now() }
        report.commands.push(call)
        await new Promise((resolve) => setTimeout(resolve, delays[cmd]))
        call.end = performance.now()
      }
      switch (cmd) {
        case "set_dialog_theme":
        case "rendered":
        case "set_language":
        case "plugin:window|request_user_attention":
          return
        case "diagnostic_mode":
        case "plugin:window|is_minimized":
          return false
        case "check_update":
          return null
        case "watch_state":
          return { active: null, report: null }
        case "history":
          return []
        case "app_icons":
          return {}
        case "recent_removals":
          return gone ? [{ app, receipt }] : []
        case "inventory_list":
          return opt.store ? [] : gone ? [neighbor] : [neighbor, app]
        case "inspect_install":
          return { bytes: app.bytes, partial: false }
        case "uninstall":
          check(!gone && opt.id === app.id, "Unexpected uninstall")
          gone = true
          return { gone: true, restart: false, receipt }
        case "scan":
          check(
            gone &&
              !scanned &&
              opt.id === app.id &&
              opt.receipt === receipt &&
              opt.mode === "standard" &&
              !opt.preview &&
              !opt.target &&
              !opt.query,
            "Unexpected scan",
          )
          scanned = true
          return {
            hits: structuredClone(hits),
            incomplete: [],
            localFolders: hits.includes(folder) ? ["folder"] : [],
          }
        case "change_files": {
          check(scanned && !opt.restore && !opt.recycle, "Unexpected action")
          const expected = scenario.endsWith("denied")
            ? ["machine"]
            : scenario === "subset"
              ? ["folder"]
              : ["folder", "key"]
          check(
            scenario !== "empty" && [...opt.ids].sort().join() === expected.join(),
            "Wrong selection",
          )
          if (scenario === "cancel") return Promise.reject("Opération annulée.")
          if (scenario.endsWith("denied")) {
            return before
              ? { done: [], errors: [system.path + " · Déplacement annulé."] }
              : { done: [], errors: [], denied: [system.id] }
          }
          report.removed.push(...opt.ids)
          return { done: opt.ids, errors: [], denied: [] }
        }
        default:
          check(false, "Unexpected bridge command: " + cmd)
      }
    },
  }
}

// Native prompts are decisions, but not additional Plume views. Count the
// target scope once, whether the UI used one click or two to act on it.
function classify(steps, scenario) {
  const views = ["catalog", "inspector"]
  const decisions = ["confirm-uninstall"]
  if (steps.includes("Recherche ciblée")) {
    views.push("scan-choice")
    decisions.push("scan-mode")
  }
  views.push("results")
  if (steps.includes("Fermer")) views.push("error")
  if (steps.some((label) => /^(Mettre|Retirer)/.test(label))) {
    decisions.push("scope", scenario === "cancel" ? "cancel-action" : "confirm-action")
  }
  if (scenario.endsWith("denied")) decisions.push("windows-refusal")
  return { views, decisions }
}

async function run(browser, scenario, capture) {
  const page = await browser.newPage({
    viewport: { width: 1216, height: 780 },
    locale: "fr-FR",
    serviceWorkers: "block",
  })
  page.setDefaultTimeout(5000)
  const errors = []
  page.on("pageerror", (e) => errors.push(e.message))
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url())
    const file = path.resolve(
      root,
      "." + (url.pathname === "/" ? "/index.html" : url.pathname),
    )
    return url.origin === "http://plume.test" &&
      file.startsWith(root + path.sep) &&
      fs.existsSync(file)
      ? route.fulfill({ path: file })
      : route.abort()
  })
  await page.addInitScript(mock, { scenario, delays, name, locked, before })
  const button = (label) => page.getByRole("button", { name: label, exact: true })
  const shot = async (label) => {
    if (capture)
      await page.screenshot({
        path: path.join(out, scenario + "-" + label + ".png"),
        animations: "disabled",
      })
  }
  const take = () => page.evaluate(() => structuredClone(window.report))
  const steps = []
  async function press(control, label) {
    await control.click()
    steps.push(label)
  }
  try {
    await page.goto("http://plume.test/")
    await button("Détails de Boreal Notes").waitFor()
    if (scenario === "normal") await shot("01-catalog")
    await press(button("Détails de Boreal Notes"), "Boreal Notes")
    await button("Désinstaller").waitFor()
    if (scenario === "normal") await shot("02-inspector")
    await press(button("Désinstaller"), "Désinstaller")
    if (before) {
      const dialog = page.getByRole("dialog", {
        name: "Rechercher les résidus ?",
        exact: true,
      })
      await dialog.waitFor()
      if (scenario === "normal") await shot("03-choice")
      await press(
        dialog.getByRole("button", { name: /^Recherche ciblée/ }),
        "Recherche ciblée",
      )
    }
    await page.waitForFunction(() =>
      window.report.commands.some((call) => call.cmd === "scan"),
    )
    if (capture && scenario === "normal") {
      await page
        .getByRole("status")
        .filter({ hasText: /analyse|recherche/i })
        .first()
        .waitFor()
      if (!before) await page.getByRole("progressbar").waitFor()
      await shot("04-progress")
    }
    if (!before) await page.locator(".directResults").waitFor()
    if (scenario === "empty") await page.getByText("Aucun résidu trouvé").waitFor()
    else if (before) await page.getByText(locked, { exact: true }).waitFor()
    else if (scenario === "denied") await button("Retirer avec Windows").waitFor()
    else await button("Mettre les 2 en quarantaine").waitFor()
    const scanned = await take()
    assert.deepEqual(
      scanned.commands.map((v) => v.cmd),
      ["uninstall", "scan"],
    )
    assert.equal(await page.getByRole("dialog").count(), 0)
    if (!before && scenario !== "empty") {
      const readOnly = page.locator(".directLocked")
      const count = scenario.startsWith("mixed") ? 3 : 1
      assert.equal(
        await readOnly.locator(":scope > summary").innerText(),
        `Lecture seule (${count})`,
      )
      assert.equal(await readOnly.getByText(locked, { exact: true }).count(), 1)
      assert.equal(await readOnly.locator("button").count(), 0)
    }
    await shot("05-results")
    const batch = scenario === "normal" || scenario === "mixed"
    const folder = page.getByRole("checkbox", { name: /AppData.*Local.*Boreal Notes/ })
    const key = page.getByRole("checkbox", { name: /HKCU.*Boreal Notes/ })
    if (batch || scenario === "subset" || scenario === "cancel") {
      if (scenario === "mixed") {
        const rows = page.locator(".directRow")
        assert.equal(await rows.count(), 6)
        assert.equal(await rows.locator("[role=checkbox]").count(), 2)
        assert.equal(
          await rows.nth(2).getByRole("button", { name: "Retirer avec Windows" }).count(),
          1,
        )
      }
      assert.equal(await folder.isChecked(), false)
      assert.equal(await key.isChecked(), false)
      if (scenario === "subset") {
        await press(folder, "Sélectionner le dossier")
        assert(await folder.isChecked())
        assert.equal(await key.isChecked(), false)
        await shot("06-selection")
        const label = before ? "Mettre en quarantaine" : "Mettre en quarantaine (1)"
        await press(button(label), label)
      } else if (before) {
        await press(
          page.getByRole("checkbox", { name: /Tout sélectionner/ }),
          "Tout sélectionner",
        )
        await press(button("Mettre en quarantaine"), "Mettre en quarantaine")
      } else {
        await press(button("Mettre les 2 en quarantaine"), "Mettre les 2 en quarantaine")
      }
      await page.waitForFunction(() => window.report.commands[2]?.end)
      await page.locator(".overlay").waitFor({ state: "hidden" })
      if (scenario === "cancel") {
        await page.getByText("Opération annulée.", { exact: true }).waitFor()
        await folder.waitFor()
      } else await folder.waitFor({ state: "hidden" })
      await key.waitFor({ state: batch ? "hidden" : "visible" })
      if (scenario === "mixed") {
        await button("Retirer avec Windows").waitFor()
        assert.equal(await page.locator(".directRow").count(), 4)
      }
    } else if (scenario === "details") {
      const readOnly = page.locator(".directLocked")
      const summary = readOnly.locator(":scope > summary")
      const reference = readOnly.getByText(locked, { exact: true })
      const note = readOnly.getByText("2 valeurs", { exact: true })
      const toggle = button("Détails")
      assert.equal(await toggle.getAttribute("aria-pressed"), "false")
      assert.equal(await reference.isVisible(), false)
      await press(summary, "Lecture seule (1)")
      await reference.waitFor()
      assert.equal(await note.isVisible(), false)
      await press(toggle, "Détails")
      assert.equal(await toggle.getAttribute("aria-pressed"), "true")
      await note.waitFor()
      await page.getByText(/Nom exact · peut contenir des données personnelles/).waitFor()
      assert.equal(await readOnly.locator("button, [role=checkbox], input").count(), 0)
      await shot("06-expanded")
      await press(toggle, "Masquer les détails")
      await note.waitFor({ state: "hidden" })
      await press(summary, "Fermer la lecture seule")
      await reference.waitFor({ state: "hidden" })
      assert.equal(await page.getByRole("checkbox", { checked: true }).count(), 0)
    } else if (scenario.endsWith("denied")) {
      if (before) {
        await press(button("Sélectionner ce groupe"), "Sélectionner ce groupe")
        await press(button("Retirer la sélection"), "Retirer la sélection")
        const dialog = page.getByRole("dialog", { name: "Éléments non déplacés" })
        await dialog.waitFor()
        await shot("06-refusal")
        await press(
          dialog.getByRole("button", { name: "Fermer", exact: true }).last(),
          "Fermer",
        )
      } else {
        if (scenario === "mixed-denied") {
          await press(folder, "Sélectionner le dossier")
          assert(await folder.isChecked())
          assert.equal(await key.isChecked(), false)
          await shot("06-selection")
        }
        await press(button("Retirer avec Windows"), "Retirer avec Windows")
        await page.getByText("Retrait interrompu · conservé", { exact: true }).waitFor()
        await button("Réessayer").waitFor()
        assert.equal(await page.getByRole("dialog").count(), 0)
        if (scenario === "mixed-denied") {
          assert(await folder.isChecked(), "Windows refusal cleared the ordinary selection")
          assert.equal(await key.isChecked(), false)
          await button("Mettre en quarantaine (1)").waitFor()
          assert.equal(await page.locator(".directRow").count(), 6)
        }
      }
    }
    const finish = button(before ? "Retour" : "Terminer")
    await finish.waitFor()
    const final = await take()
    assert.deepEqual(final.violations, [])
    assert.deepEqual(
      final.removed.sort(),
      batch ? ["folder", "key"] : scenario === "subset" ? ["folder"] : [],
    )
    assert.equal(final.commands.length, ["empty", "details"].includes(scenario) ? 2 : 3)
    assert.equal(final.clicks.length, steps.length)
    await shot("07-outcome")
    const cleanupClicks = steps.length
    await press(finish, before ? "Retour" : "Terminer")
    await button("Détails de Atlas Studio").waitFor()
    assert.equal(await button("Détails de Boreal Notes").count(), 0)
    const end = await take()
    assert.equal(end.commands.length, final.commands.length)
    assert.equal(end.clicks.length, steps.length)
    assert.deepEqual(errors, [])
    const timings = end.commands.map(({ cmd, start, end }) => ({
      command: cmd,
      simulatedMs: delays[cmd],
      observedMs: Math.round(end - start),
    }))
    return {
      scenario,
      clicksToOutcome: cleanupClicks,
      clicksToList: steps.length,
      observedUI: end.clicks.map((v) => v.label),
      steps,
      ...classify(steps, scenario),
      // One prompt per native request, not part of the Playwright click count.
      simulatedNativeConfirmations: end.commands.filter((x) =>
        ["uninstall", "change_files"].includes(x.cmd),
      ).length,
      simulatedWindowsRefusals: scenario.endsWith("denied") ? 1 : 0,
      timings,
      simulatedWaitMs: timings.reduce((n, t) => n + t.simulatedMs, 0),
      observedWaitMs: timings.reduce((n, t) => n + t.observedMs, 0),
      observedToListMs: Math.round(end.clicks.at(-1).at - end.clicks[0].at),
    }
  } catch (e) {
    console.error(
      scenario,
      errors,
      await take(),
      (await page.locator("body").innerText()).slice(-800),
    )
    throw e
  } finally {
    await page.close()
  }
}

;(async () => {
  const browser = await chromium.launch({ headless: true })
  try {
    const results = []
    for (const scenario of selected.length ? selected : scenarios) {
      // Screenshots are replayed separately so they cannot affect measurements.
      const measurement = await run(browser, scenario, false)
      const replay = await run(browser, scenario, true)
      assert.deepEqual(measurement.steps, replay.steps)
      results.push(measurement)
      console.log(JSON.stringify(measurement))
    }
    const report = selected.length ? "report-" + selected.join("-") + ".json" : "report.json"
    fs.writeFileSync(
      path.join(out, report),
      JSON.stringify({ variant, buildId, results }, null, 2) + "\n",
    )
  } finally {
    await browser.close()
  }
})().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
