// Offline replay of two scans and reversible batch operations from the Aster lab.
// node qa/removal-flow.cjs before <journey.json> qa/output/kept-items/before
// node qa/removal-flow.cjs after <journey.json> dist
// Set PLUME_QA_COVERAGE=1 to include the incomplete-source scenarios.
const assert = require("node:assert/strict")
const fs = require("node:fs")
const path = require("node:path")
const crypto = require("node:crypto")
const { chromium } = require("playwright")
const [side, source, bundle] = process.argv.slice(2)
assert(
  ["before", "after"].includes(side) && source,
  "Specify before/after, fixture and bundle",
)
const before = side === "before"
const root = path.resolve(
  __dirname,
  "..",
  bundle || (before ? "qa/output/kept-items/before" : "dist"),
)
const compact = process.env.PLUME_QA_COMPACT === "1"
const coverage = !before && process.env.PLUME_QA_COVERAGE === "1"
const viewport = compact ? { width: 930, height: 620 } : { width: 1320, height: 910 }
const out = path.join(
  __dirname,
  coverage ? "output/coverage" : "output/kept-items/flow",
  side + (compact ? "-compact" : "-results"),
)
const sha = (data) => crypto.createHash("sha256").update(data).digest("hex")
const fixture = JSON.parse(fs.readFileSync(source, "utf8").replace(/^\uFEFF/, ""))
const { app, sister, uninstall, group, groupStandard } = fixture
assert.equal(app.name, "Aster Reader")
assert.equal(sister.name, "Aster Reader Beta")
assert(uninstall.gone && uninstall.receipt)
const ids = (items) => items.map((f) => f.id).sort()
for (const test of [groupStandard, group]) {
  assert(test?.scan, "Provide the native fixture with batch operations")
  const rows = test.scan.hits
  const allowed = rows.filter((f) => f.movable)
  assert.equal(allowed.length, 2)
  assert.equal(rows.length, test === group ? 9 : 6)
  assert.deepEqual(ids(allowed), [...test.ids].sort())
  assert.deepEqual(ids(allowed), [...test.held.done].sort())
  assert.deepEqual(ids(test.vault), [...test.restored.done].sort())
  assert.deepEqual(allowed.map((f) => f.path).sort(), test.vault.map((f) => f.path).sort())
  assert(!rows.some((f) => f.path.includes(sister.name)))
}
const html = fs.readFileSync(path.join(root, "index.html"), "utf8")
const names = [
  "/index.html",
  ...Array.from(html.matchAll(/(?:src|href)="(\/assets\/[\w.-]+)"/g), (m) => m[1]),
]
assert.equal(names.length, 3)
const files = Object.fromEntries(names.map((k) => [k, fs.readFileSync(path.join(root, k))]))
const report = {
  side,
  viewport,
  source: sha(fs.readFileSync(source)),
  bundle: Object.fromEntries(names.map((k) => [k, sha(files[k])])),
  cases: [],
}
fs.mkdirSync(out, { recursive: true })

// The browser only sees lab data. The permission denial, empty scan, simulated
// confirmation rejection and UI display delays are additional controls.
const windows = {
  id: "test-windows",
  category: "Dossier",
  name: app.name,
  path: "C:\\PlumeLab\\Program Files\\Aster Reader\\Logs",
  bytes: 0,
  movable: true,
  partial: false,
  reviewed: true,
  systemBin: true,
  note: "Corbeille Windows · autorisation possible",
}
function simulate({ fixture, windows, scenario, english, detailed, single }) {
  const { app, sister, uninstall, group, groupStandard } = fixture
  const prefs = { language: english ? "en" : "fr", theme: "dark" }
  if (scenario === "legacy") prefs.after = "auto"
  localStorage.setItem("prefs", JSON.stringify(prefs))
  const qa = (window.__qa = { commands: [], scans: [], changes: [], issues: [] })
  const fail = (reason) => {
    qa.issues.push(reason)
    throw Error(reason)
  }
  const avoid = () => fail("Unexpected access to the operating system")
  Object.defineProperty(navigator, "clipboard", {
    value: { writeText: avoid, readText: avoid },
  })
  window.open = avoid
  document.execCommand = avoid
  const same = (a, b) => JSON.stringify([...a].sort()) === JSON.stringify([...b].sort())
  let gone = detailed,
    active,
    vault = []
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
    invoke: async (cmd, opt = {}) => {
      qa.commands.push(cmd)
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
        case "inspect_install":
          return { bytes: app.bytes, partial: false }
        case "inventory_list":
          return structuredClone(opt.store ? [] : gone ? [sister] : [app, sister])
        case "recent_removals":
          return gone ? [{ app: structuredClone(app), receipt: uninstall.receipt }] : []
        case "uninstall":
          if (gone || opt.id !== app.id) fail("Unexpected uninstall")
          gone = true
          return structuredClone(uninstall)
        case "scan": {
          if (
            !gone ||
            opt.id !== app.id ||
            opt.receipt !== uninstall.receipt ||
            opt.query ||
            opt.target ||
            opt.preview ||
            !["standard", "deep"].includes(opt.mode)
          )
            fail("Bad scan scope")
          qa.scans.push(opt.mode)
          active = opt.mode === "deep" ? group : groupStandard
          const scan = structuredClone(active.scan)
          if (scenario.includes("partial-")) {
            scan.incomplete = ["Tâches planifiées"]
            if (scenario.includes("nohits-")) scan.hits = []
          }
          if (scenario === "empty") return { hits: [], localFolders: [], incomplete: [] }
          if (scenario === "denied") scan.hits.push(windows)
          // Keep the two genuine eligible hits. Limit only the read-only rows
          // to a single native example to exercise the singular form.
          if (single)
            scan.hits = scan.hits.filter(
              (f) => f.movable || f === scan.hits.find((item) => !item.movable),
            )
          await new Promise((resolve) => setTimeout(resolve, 300))
          return scan
        }
        case "vault":
          return structuredClone(vault)
        case "change_files": {
          qa.changes.push(structuredClone(opt))
          if (!active || opt.recycle || scenario === "empty") fail("Unexpected cleanup")
          if (opt.restore) {
            if (
              !vault.length ||
              !same(
                opt.ids,
                vault.map((f) => f.id),
              )
            )
              fail("Bad restore")
            vault = []
            return structuredClone(active.restored)
          }
          if (scenario === "denied") {
            if (!same(opt.ids, [windows.id])) fail("Unexpected batch on protected row")
            return { done: [], denied: [windows.id], errors: [] }
          }
          if (!same(opt.ids, active.ids) || !opt.selection) fail("Invalid batch")
          if (scenario === "cancel") return typeof fixture.cancelled === "string" ? Promise.reject(fixture.cancelled) : fixture.cancelled
          vault = structuredClone(active.vault)
          return structuredClone(active.held)
        }
        default:
          fail("Unexpected native command: " + cmd)
      }
    },
  }
}

async function inspectKept({
  page,
  direct,
  detailed,
  locked,
  eligible,
  english,
  shot,
  press,
}) {
  const result = detailed ? page.locator(".findingResults") : direct
  const oldDetailed = before && detailed
  const details = result.locator(before ? ".directLocked" : "details.keptItems")
  const summary = oldDetailed
    ? result.locator(".protectedHeading")
    : details.locator(":scope > summary")
  const rowSelector = detailed ? ".file.protected" : ".directRow[data-kind=locked]"
  const rows = result.locator(rowSelector)
  const count = locked.length
  const label = before
    ? (english ? "Items left in place" : "Éléments laissés en place") + " (" + count + ")"
    : english
      ? count + (count === 1 ? " item kept" : " items kept")
      : count + (count === 1 ? " élément conservé" : " éléments conservés")
  await summary.waitFor()
  const instructions =
    count === 1
      ? english
        ? "Nothing to do here. Do not delete this item manually."
        : "Rien à faire ici. Ne le supprimez pas manuellement."
      : english
        ? "Nothing to do here. Do not delete these items manually."
        : "Rien à faire ici. Ne les supprimez pas manuellement."
  const why = english ? "See why" : "Voir pourquoi"
  const headline = (await summary.innerText()).replace(/\s+/g, " ").trim()
  if (before) assert.equal(headline, label)
  else {
    for (const phrase of [label, why, instructions]) {
      const text = summary.getByText(phrase, { exact: true })
      assert(await text.isVisible(), headline)
      assert(
        await text.evaluate((el) => {
          const rect = el.getBoundingClientRect()
          const style = getComputedStyle(el)
          const onTop = document.elementFromPoint(
            rect.x + rect.width / 2,
            rect.y + rect.height / 2,
          )
          return (
            Number(style.opacity) > 0 &&
            rect.left >= 0 &&
            rect.right <= innerWidth &&
            el.scrollWidth <= el.clientWidth + 1 &&
            el.scrollHeight <= el.clientHeight + 1 &&
            el.contains(onTop)
          )
        }),
        "Obscured text: " + phrase,
      )
    }
    const visible = await summary.evaluate((el) => {
      const rect = el.getBoundingClientRect()
      const clip = el.closest(".scroll").getBoundingClientRect()
      return (
        rect.top >= clip.top - 1 &&
        rect.bottom <= clip.bottom + 1 &&
        rect.right <= innerWidth &&
        el.scrollWidth <= el.clientWidth + 1 &&
        el.scrollHeight <= el.clientHeight + 1
      )
    })
    assert(visible, "Clipped collapsed guidance: " + headline)
  }
  assert.equal(await rows.count(), count)
  if (!oldDetailed) {
    assert.equal(await details.getAttribute("open"), null)
    assert.equal(await details.locator(rowSelector).count(), count)
    assert(!(await rows.first().isVisible()))
  }
  await shot("collapsed")
  if (!oldDetailed) await press(summary, label, true)
  if (!before)
    assert(
      await summary
        .getByText(english ? "Hide reasons" : "Masquer", { exact: true })
        .isVisible(),
    )
  const notes = []
  // The detailed list uses content-visibility:auto. Let Chromium paint the
  // previously collapsed rows before measuring visible labels and clipping.
  await rows.first().scrollIntoViewIfNeeded()
  await shot("expanded")
  for (const f of locked) {
    const row = rows.filter({ has: page.getByText(f.path, { exact: true }) })
    assert.equal(await row.count(), 1)
    assert.equal(await row.locator("[role=checkbox], input, .rowAction").count(), 0)
    const reason = row.locator(".findingReason")
    await row.scrollIntoViewIfNeeded()
    await reason.waitFor()
    const text = (await reason.innerText()).trim()
    assert(text.length > 4)
    const visible = await reason.evaluate((el) => {
      const style = getComputedStyle(el)
      return (
        style.display !== "none" &&
        style.visibility === "visible" &&
        Number(style.opacity) > 0 &&
        el.scrollHeight <= el.clientHeight + 1 &&
        el.scrollWidth <= el.clientWidth + 1
      )
    })
    if (!before) assert(visible, "Clipped reason: " + f.path + " · " + text)
    notes.push({ path: f.path, reason: text, visible })
  }
  await rows.last().scrollIntoViewIfNeeded()
  await shot("end")
  if (!oldDetailed) await press(summary, label, true)
  if (!before) {
    // The fixture contains two personal settings, neither eligible for bulk selection.
    assert.equal(await result.locator(".selectVisible").count(), 0)
    const candidates = result.locator(detailed ? ".file" : ".directRow")
    const choices = eligible.map((hit) =>
      candidates.filter({ has: page.getByText(hit.path, { exact: true }) }).getByRole("checkbox"),
    )
    assert.equal(choices.length, 2)
    for (const choice of choices) {
      await choice.click()
      assert(await choice.isChecked())
    }
    assert.equal(await candidates.getByRole("checkbox", { checked: true }).count(), 2)
    assert.equal(await rows.locator("button[aria-checked=true]").count(), 0)
    await shot("checked")
    for (const choice of choices) await choice.click()
    if (detailed && count === 7) {
      const search = page.getByPlaceholder(english ? "Filter by path" : "Filtrer par chemin")
      await search.fill("HKLM")
      const one = english ? "1 item kept" : "1 élément conservé"
      await details.locator("summary").filter({ hasText: one }).waitFor()
      const notice = english
        ? "Nothing to do here. Do not delete this item manually."
        : "Rien à faire ici. Ne le supprimez pas manuellement."
      assert(await summary.getByText(notice, { exact: true }).isVisible())
      assert(await details.evaluate((el) => el.open))
      assert.equal(await rows.count(), 1)
      assert(await rows.locator(".findingReason").isVisible())
      assert.equal(await result.getByRole("checkbox").count(), 0)
      await shot("filtered")
    }
  }
  return { label, headline, notes }
}

async function replay(browser, scenario) {
  const english = scenario.startsWith("en-")
  const detailed = scenario.includes("detailed-")
  const single = scenario.endsWith("single")
  const advanced = scenario.endsWith("advanced")
  const counts = single || advanced || scenario.endsWith("normal")
  const proof = advanced ? group : groupStandard
  const eligible = proof.scan.hits.filter((f) => f.movable)
  const locked = proof.scan.hits.filter((f) => !f.movable).slice(0, single ? 1 : undefined)
  const page = await browser.newPage({
    viewport,
    locale: english ? "en-US" : "fr-FR",
    permissions: [],
    serviceWorkers: "block",
  })
  const errors = []
  page.setDefaultTimeout(4500)
  page.on("popup", () => errors.push("Unexpected popup"))
  page.on("pageerror", (err) => errors.push(err.message))
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url())
    const body = files[url.pathname === "/" ? "/index.html" : url.pathname]
    if (url.origin !== "https://plume.invalid" || !Buffer.isBuffer(body)) {
      errors.push("Blocked unknown URL")
      return route.abort()
    }
    const type = url.pathname.endsWith(".js")
      ? "text/javascript"
      : url.pathname.endsWith(".css")
        ? "text/css"
        : "text/html"
    return route.fulfill({ body, contentType: type + "; charset=utf-8" })
  })
  await page.addInitScript(simulate, { fixture, windows, scenario, english, detailed, single })
  const state = () => page.evaluate(() => structuredClone(window.__qa))
  const button = (label) => page.getByRole("button", { name: label, exact: true })
  const direct = page.locator(".directResults")
  const rows = direct.locator(".directRow")
  const check = (f) => direct.getByRole("checkbox", { name: f.path, exact: true })
  const selected = async () => Promise.all(eligible.map((f) => check(f).isChecked()))
  const shots = [],
    steps = [],
    notes = [],
    expected = []
  const shot = async (label) => {
    const file = scenario + "-" + label + ".png"
    await page.screenshot({ path: path.join(out, file), animations: "disabled" })
    shots.push(file)
  }
  async function press(control, label, optional = false) {
    await control.click()
    steps.push({ label, optional })
  }
  async function verify() {
    const s = await state()
    assert.deepEqual(errors, [])
    assert.deepEqual(s.issues, [])
    assert.deepEqual(s.changes, expected)
    assert.equal(s.commands.filter((c) => c === "uninstall").length, detailed ? 0 : 1)
    return s
  }
  try {
    await page.goto("https://plume.invalid/")
    if (detailed) {
      await press(button(english ? "Leftovers" : "Résidus"), "Résidus")
      await press(
        page.getByRole("button", {
          name: english ? /^Aster Reader .*Scan$/ : /^Aster Reader .*Analyser$/,
        }),
        app.name,
      )
    } else {
      const appRow = button(english ? "Details for Aster Reader" : "Détails de Aster Reader")
      await appRow.waitFor()
      if (scenario === "normal") await shot("01-list")
      await press(appRow, app.name)
      const uninstall = button(english ? "Uninstall" : "Désinstaller")
      await uninstall.waitFor()
      if (scenario === "normal") await shot("02-inspector")
      await press(uninstall, "Désinstaller")
    }
    const choice = page.getByRole("dialog", {
      name: english ? "Scan for leftovers" : "Rechercher les résidus",
      exact: true,
    })
    const radio = (name) => choice.getByRole("radio", { name, exact: true })
    const option = radio(english ? "Advanced" : "Avancé")
    await choice.waitFor()
    assert(await radio("Normal").isChecked())
    assert(!(await option.isChecked()))
    await choice.getByText(english ? "Recommended" : "Recommandé", { exact: true }).waitFor()
    if (advanced) {
      await press(option, "Avancé")
      assert(await option.isChecked())
    }
    if (!detailed && !english) await shot("03-choice")
    assert.deepEqual((await verify()).scans, [])
    await press(button(english ? "Scan" : "Scanner"), "Scanner")
    const mode = advanced ? "deep" : "standard"
    if (scenario === "normal" || scenario === "advanced") {
      await page.waitForFunction((mode) => window.__qa.scans.includes(mode), mode)
      await shot("04-progress")
    }
    const partial = scenario.includes("partial-")
    const noHits = scenario.includes("nohits-")
    if (!before) {
      // A recent uninstall opens the same simple results as an immediate scan.
      await direct.waitFor()
      if (detailed && !noHits) await press(button(english ? "Details" : "Détails"), "Détails")
    }
    if (detailed && (!noHits || before))
      await page.locator(noHits ? ".empty" : ".findingResults").waitFor()
    else await direct.waitFor()
    await page.locator(".overlay").waitFor({ state: "hidden" })
    assert.deepEqual((await verify()).scans, [mode])
    if (partial) {
      const notice = page.getByText(english ? /all scheduled tasks/ : /toutes les tâches planifiées/)
      await notice.waitFor()
      assert.equal(await notice.count(), 1)
      assert.equal(await page.getByText(/Aucun résidu trouvé|No leftovers found/).count(), 0)
      assert.equal(await page.getByText(/^(Analyse partielle|Partial scan)$/).count(), 0)
      if (!detailed && !noHits) assert.deepEqual(await selected(), [false, false])
      await shot("coverage")
      await verify()
      report.cases.push({ scenario, shots, steps, scans: [mode] })
      console.log(scenario, "incomplete source visible")
      return
    }
    let label = "",
      headline = ""
    if (counts) {
      const evidence = await inspectKept({
        page,
        direct,
        detailed,
        locked,
        eligible,
        english,
        shot,
        press,
      })
      notes.push(...evidence.notes)
      label = evidence.label
      headline = evidence.headline
      assert.equal(await page.getByRole("checkbox", { checked: true }).count(), 0)
      await verify()
    }
    // The primary French journey also exercises recovery, permissions and cancellation.
    if (scenario === "empty" || scenario === "legacy") {
      await shot("05-results")
      if (scenario === "empty") {
        await direct.getByText("Aucun résidu trouvé").waitFor()
        assert.equal(await rows.count(), 0)
      }
      await press(button("Terminer"), "Terminer")
      await button("Détails de Aster Reader Beta").waitFor()
    } else if (!detailed && !english && !single) {
      assert.deepEqual(await selected(), [false, false])
      if (!before) assert.equal(await direct.locator(".selectVisible").count(), 0)
      const remove = direct.getByRole("button", { name: /^Supprimer la sélection/ })
      await shot("05-results")
      await direct.getByRole("heading", { name: /Fichiers et dossiers/ }).waitFor()
      await direct.getByRole("heading", { name: /Registre/ }).waitFor()
      assert(await remove.isDisabled())
      // The small checkbox hit area must not overlap adjacent full-width rows.
      const contained = await direct.getByRole("checkbox").evaluateAll((buttons) =>
        buttons.every((el) => {
          const rect = el.getBoundingClientRect()
          const parent = el.parentElement.getBoundingClientRect()
          return (
            getComputedStyle(el, "::before").content === "none" &&
            rect.top >= parent.top &&
            rect.bottom <= parent.bottom &&
            rect.left >= parent.left &&
            rect.right <= parent.right
          )
        }),
      )
      assert(contained, "Checkbox target extends outside its row")
      assert.equal(
        await rows.locator("[role=checkbox]").count(),
        scenario === "denied" ? 3 : 2,
      )
      if (scenario === "denied") {
        for (const f of eligible) await press(check(f), f.category)
        assert.deepEqual(await selected(), [true, true])
        assert.equal(await check(windows).isChecked(), false)
        const row = rows.filter({ hasText: windows.path })
        const control = row.getByRole("button", { name: "Retirer avec Windows", exact: true })
        // A row command cannot start a second cleanup while a selection is pending.
        assert.equal(await control.count(), 0)
        await press(button("Effacer la sélection"), "Effacer la sélection")
        assert.deepEqual(await selected(), [false, false])
        await verify()
        await shot("06-permission")
        await press(control, "Retirer avec Windows")
        expected.push({ ids: [windows.id], restore: false, recycle: false, selection: true })
        await row.getByText("Autorisation non accordée", { exact: true }).waitFor()
        await row.getByRole("button", { name: "Réessayer" }).waitFor()
        assert.deepEqual(await selected(), [false, false])
        assert.equal(await check(windows).isChecked(), false)
        await shot("07-denied")
        for (const f of eligible) await press(check(f), f.category)
        assert.deepEqual(await selected(), [true, true])
        assert.equal(await check(windows).isChecked(), false)
        await verify()
        await press(button("Terminer"), "Terminer")
        await button("Détails de Aster Reader Beta").waitFor()
      } else {
        if (before) await press(direct.getByRole("checkbox", { name: /^Tout sélectionner/ }), "Tout sélectionner")
        else for (const f of eligible) await press(check(f), f.category)
        assert.deepEqual(await selected(), [true, true])
        assert.equal(await rows.getByRole("checkbox", { checked: true }).count(), 2)
        await shot("07-selected")
        await verify()
        await press(remove, "Supprimer la sélection")
        expected.push({ ids: proof.ids, restore: false, recycle: false, selection: true })
        if (scenario === "cancel") {
          if (typeof fixture.cancelled === "string") {
            await page.getByText(fixture.cancelled, { exact: true }).waitFor()
          } else {
            assert.deepEqual(fixture.cancelled, { cancelled: true, done: [], denied: [], errors: [] })
            await page.locator(".overlay").waitFor({ state: "hidden" })
            assert.equal(await page.getByText("Éléments non déplacés", { exact: true }).count(), 0)
            assert.equal(await page.getByText("Opération annulée.", { exact: true }).count(), 0)
          }
          assert.deepEqual(await selected(), [true, true])
          await shot("08-cancelled")
        } else {
          await direct.getByText(/2 éléments supprimés/).waitFor()
          await verify()
          assert.equal(await rows.count(), locked.length)
          await shot("08-removed")
          await press(button("Restaurer"), "Restaurer")
          const vault = page.locator(".findingResults")
          await vault.locator(".file").nth(1).waitFor()
          assert.equal(await vault.locator(".file").count(), 2)
          await shot("09-vault")
          await press(
            vault.getByRole("checkbox", { name: /^Tout sélectionner/ }),
            "Tout sélectionner",
          )
          assert.equal(
            await vault.locator(".file").getByRole("checkbox", { checked: true }).count(),
            2,
          )
          await shot("10-restore")
          await press(button("Restaurer"), "Restaurer")
          expected.push({ ids: proof.vault.map((f) => f.id), restore: true, recycle: false })
          await page
            .getByText("Aucun élément à restaurer", {
              exact: true,
            })
            .waitFor()
          await shot("11-restored")
        }
      }
    }
    const qa = await verify()
    report.cases.push({
      scenario,
      label,
      headline,
      scans: qa.scans,
      changes: qa.changes,
      steps,
      shots,
      notes,
    })
    console.log(
      scenario,
      qa.scans.join(", "),
      qa.changes.map((c) => c.ids.length),
      shots.length,
      "screenshots",
    )
  } catch (e) {
    console.error(
      scenario,
      errors,
      await state(),
      (await page.locator("body").innerText()).slice(-920),
    )
    throw e
  } finally {
    await page.close()
  }
}
;(async () => {
  const browser = await chromium.launch({ headless: true })
  try {
    const scenarios = ["normal", "advanced", "single"].flatMap((name) => [
      name,
      "detailed-" + name,
      "en-" + name,
      "en-detailed-" + name,
    ])
    if (!before) scenarios.push("empty", "denied", "cancel", "legacy")
    if (coverage) {
      for (const prefix of ["", "en-", "detailed-", "en-detailed-"]) {
        scenarios.push(prefix + "partial-advanced", prefix + "partial-nohits-advanced")
      }
    }
    for (const scenario of scenarios) await replay(browser, scenario)
    fs.writeFileSync(path.join(out, "report.json"), JSON.stringify(report, null, 2) + "\n")
  } finally {
    await browser.close()
  }
})().catch((err) => {
  console.error(err)
  process.exitCode = 1
})
