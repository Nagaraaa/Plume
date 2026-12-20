// Offline replay via Residues > Recent uninstall. See removal-flow.cjs for the
// separate Applications journey. Keep archived screenshots untouched.
// node qa/row-actions.cjs before <path-to-journey.json>
// node qa/row-actions.cjs after  <path-to-journey.json> [dist]
// Set PLUME_QA_COMPACT=1 to replay at the minimum window size.
// Archive the original frontend in qa/output/kept-items/before before rebuilding.
const assert = require("node:assert/strict")
const fs = require("node:fs"),
  path = require("node:path"),
  crypto = require("node:crypto")
const { chromium } = require("playwright")
const [side, source, bundle] = process.argv.slice(2)
assert(
  ["before", "after"].includes(side) && source,
  "Expected before or after and a scan fixture",
)
const before = side === "before"
const home = path.join(__dirname, "output", "kept-items")
const root = path.resolve(
  __dirname,
  "..",
  bundle || (before ? "qa/output/kept-items/before" : "dist"),
)
const compact = process.env.PLUME_QA_COMPACT === "1"
const viewport = compact ? { width: 930, height: 620 } : { width: 1320, height: 910 }
const out = path.join(home, "detailed", side + (compact ? "-compact" : "-results"))
const read = (f) => fs.readFileSync(f, "utf8")
const sha = (data) => crypto.createHash("sha256").update(data).digest("hex")
const fixture = JSON.parse(read(source).replace(/^\uFEFF/, ""))
const { app, sister, uninstall, folder, key, deep } = fixture
assert.equal(app.name, "Aster Reader")
assert.equal(sister.name, app.name + " Beta")
assert(uninstall.gone && uninstall.receipt)
assert(!deep.hits.some((f) => f.path.includes(sister.name)))
const html = read(path.join(root, "index.html"))
const assets = [
  "/index.html",
  ...Array.from(html.matchAll(/(?:src|href)="(\/assets\/[\w.-]+)"/g), (m) => m[1]),
]
const files = Object.fromEntries(
  assets.map((file) => [file, fs.readFileSync(path.join(root, file))]),
)
assert.equal(assets.length, 3)
const report = {
  side,
  viewport,
  assets: Object.fromEntries(assets.map((file) => [file, sha(files[file])])),
  source: sha(read(source)),
  cases: [],
}
fs.mkdirSync(out, { recursive: true })
const windows = {
  id: "simulated-windows",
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
// Exercise the read-only branches that the native Aster fixture does not hit.
const references = [
  {
    id: "shared",
    category: "Valeur de registre",
    path: "HKCU\\Software\\Classes\\.aster",
    note: "Association partagée · lecture seule",
  },
  {
    id: "system",
    category: "Référence système",
    path: "Windows",
    note: "Référence système · lecture seule",
  },
  {
    id: "peer",
    category: "Dossier",
    path: "C:\\PlumeLab\\Common\\Pollen Labs",
    note: "Autre application inscrite · lecture seule",
  },
].map((item) => ({ ...windows, ...item, reviewed: false, systemBin: false, movable: false }))
const copy = "Copier le chemin",
  hold = "Mettre en quarantaine",
  restore = "Restaurer",
  remove = "Retirer avec Windows"

// Fresh context, no Tauri host. The fixture contains isolated native responses.
// Windows' permission prompt is simulated independently of the fixture.
function simulate({ fixture, windows, extra, cancel, language }) {
  const { app, sister, uninstall, folder, key } = fixture
  localStorage.setItem("prefs", JSON.stringify({ language, theme: "dark" }))
  const state = (window.__qa = { commands: [], changes: [], copies: [], errors: [], scans: 0 })
  const fail = (reason) => {
    state.errors.push(reason)
    throw Error(reason)
  }
  Object.defineProperty(navigator, "clipboard", {
    value: {
      writeText: async (text) => {
        state.copies.push(text)
      },
      readText: () => fail("Clipboard read"),
    },
  })
  document.execCommand = () => fail("External clipboard command")
  window.open = () => fail("Unexpected new window")
  let current,
    vault = []
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
    invoke: async (cmd, opt = {}) => {
      state.commands.push(cmd)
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
          return structuredClone(opt.store ? [] : [sister])
        case "recent_removals":
          return [{ app: structuredClone(app), receipt: uninstall.receipt }]
        case "scan": {
          if (
            ++state.scans !== 1 ||
            opt.id !== app.id ||
            opt.receipt !== uninstall.receipt ||
            opt.query ||
            opt.target ||
            opt.preview ||
            opt.mode !== "deep"
          )
            fail("Unexpected scan scope")
          const scan = structuredClone(fixture.deep)
          if (extra) scan.hits.push(windows)
          return scan
        }
        case "vault":
          return structuredClone(vault)
        case "change_files": {
          state.changes.push(structuredClone(opt))
          if (opt.recycle || opt.ids.length !== 1) fail("Unexpected batch")
          const id = opt.ids[0]
          if (opt.restore) {
            if (!current || !vault.some((v) => v.id === id)) fail("Bad restore")
            vault = []
            return structuredClone(current.restored)
          }
          if (extra && id === windows.id) return { done: [], denied: [id], errors: [] }
          current = [folder, key].find((v) => v.id === id)
          if (!current) fail("Not eligible")
          if (cancel) return typeof fixture.cancelled === "string" ? Promise.reject(fixture.cancelled) : fixture.cancelled
          vault = structuredClone(current.vault)
          return structuredClone(current.held)
        }
        default:
          fail("Unexpected native command: " + cmd)
      }
    },
  }
}
async function replay(browser, name) {
  const english = name.startsWith("en-")
  const referencesOnly = name.endsWith("references")
  const extra = name === "windows",
    cancel = name === "cancel"
  const page = await browser.newPage({
    viewport,
    locale: english ? "en-US" : "fr-FR",
    permissions: [],
    serviceWorkers: "block",
  })
  const issues = []
  page.setDefaultTimeout(4500)
  page.on("popup", () => issues.push("Unexpected popup"))
  page.on("pageerror", (err) => issues.push(err.message))
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url())
    const body = files[url.pathname === "/" ? "/index.html" : url.pathname]
    if (url.origin !== "https://plume.invalid" || !Buffer.isBuffer(body)) {
      issues.push("Blocked unknown URL")
      return route.abort()
    }
    const contentType = url.pathname.endsWith(".js")
      ? "text/javascript"
      : url.pathname.endsWith(".css")
        ? "text/css"
        : "text/html"
    return route.fulfill({ body, contentType: contentType + "; charset=utf-8" })
  })
  const lab = referencesOnly
    ? { ...fixture, deep: { hits: references, incomplete: [], localFolders: [] } }
    : fixture
  await page.addInitScript(simulate, {
    fixture: lab,
    windows,
    extra,
    cancel,
    language: english ? "en" : "fr",
  })
  const state = () => page.evaluate(() => structuredClone(window.__qa))
  const button = (label) => page.getByRole("button", { name: label, exact: true })
  const shot = (label) =>
    page.screenshot({
      path: path.join(out, name + "-" + label + ".png"),
      animations: "disabled",
    })
  const rows = page.locator(".findingResults .file")
  const row = (hit) => rows.filter({ has: page.getByText(hit.path, { exact: true }) })
  const checkbox = (hit) => row(hit).getByRole("checkbox")
  const hit = (entry) => deep.hits.find((f) => f.id === entry.id)
  const menu = page.getByRole("menu")
  const item = (label) => menu.getByRole("menuitem", { name: label, exact: true })
  const records = [],
    expected = [],
    copied = []
  async function check() {
    const s = await state()
    assert.equal(s.scans, 1)
    assert.deepEqual(s.errors, [])
    assert.deepEqual(issues, [])
    assert.deepEqual(s.changes, expected)
    assert.deepEqual(s.copies, copied)
  }
  async function open(line, target, action, via, shotName) {
    await line.scrollIntoViewIfNeeded()
    const trigger = line.getByRole("button", { name: "Plus d’options", exact: true })
    if (via === "right") await line.click({ button: "right", position: { x: 415, y: 21 } })
    else await trigger.click()
    await menu.waitFor()
    assert.equal(await menu.getAttribute("aria-label"), target.path)
    const words = await menu.getByRole("menuitem").allInnerTexts()
    assert.deepEqual([...words].sort(), !action ? [copy] : [action, copy].sort())
    const reason = menu.locator(".findingReason")
    let explanation = ""
    if (!action) {
      await reason.waitFor()
      explanation = (await reason.innerText()).trim()
      assert(explanation.length > 4)
      assert.equal((await line.locator(".findingReason").innerText()).trim(), explanation)
      assert.equal(await reason.evaluate((el) => el.clientHeight >= el.scrollHeight - 1), true)
    }
    const bounds = await menu.boundingBox()
    assert(
      bounds.x >= 0 &&
        bounds.y >= 0 &&
        bounds.x + bounds.width <= viewport.width + 1 &&
        bounds.y + bounds.height <= viewport.height + 1,
    )
    records.push({ id: target.id, via, words, explanation })
    if (action && !shotName) {
      await page.keyboard.press("ArrowDown")
      assert(await item(copy).evaluate((el) => el === document.activeElement))
      await page.keyboard.press("ArrowUp")
      assert(await item(action).evaluate((el) => el === document.activeElement))
    }
    if (shotName) await shot(shotName)
    await check()
  }
  async function copyFromMenu(target) {
    await item(copy).click()
    await menu.waitFor({ state: "hidden" })
    await page.locator(".toast").filter({ hasText: "Copié" }).click()
    copied.push(target.path)
    await check()
  }
  async function inspect(line, target, action, label, via = "right") {
    await open(line, target, action, via === "right" ? "dots" : "right")
    await copyFromMenu(target)
    await open(line, target, action, via, label)
  }
  async function send(target, action, control = item(action)) {
    expected.push({
      ids: [target.id],
      restore: action === restore,
      recycle: false,
      ...(!before && action !== restore ? { selection: true } : {}),
    })
    await control.click()
    await menu.waitFor({ state: "hidden" })
    await page.waitForFunction((count) => window.__qa.changes.length >= count, expected.length)
    await check()
  }
  async function dismiss() {
    await page.keyboard.press("Escape")
    await menu.waitFor({ state: "hidden" })
  }
  try {
    await page.goto("https://plume.invalid/")
    await button(english ? "Leftovers" : "Résidus").click()
    const current = page.getByRole("button", {
      name: english ? /^Aster Reader .*Scan$/ : /^Aster Reader .*Analyser$/,
    })
    await current.waitFor()
    if (name === "folder") await shot("recent")
    await current.click()
    const dialog = page.getByRole("dialog", {
      name: english ? "Scan for leftovers" : "Rechercher les résidus",
      exact: true,
    })
    const deepScan = dialog.getByRole("radio", {
      name: english ? "Advanced" : "Avancé",
      exact: true,
    })
    await deepScan.waitFor()
    if (name === "folder") await shot("scan")
    await deepScan.click()
    assert.equal((await state()).scans, 0)
    await button(english ? "Scan" : "Scanner").click()
    if (!before) await button(english ? "Details" : "Détails").click()
    await rows.first().waitFor()
    await check()
    for (const f of lab.deep.hits) {
      const quick = row(f).locator(".rowAction")
      if (!before) {
        assert.equal(await quick.count(), 0)
        if (f.movable) assert.equal(await checkbox(f).count(), 1)
      } else if (f.movable) {
        // The list uses content-visibility:auto. Let the row paint before
        // checking rendered text, especially at the minimum window size.
        await quick.scrollIntoViewIfNeeded()
        await quick.evaluate(
          (el) =>
            new Promise((resolve) =>
              requestAnimationFrame(() => requestAnimationFrame(resolve)),
            ),
        )
        assert(await quick.isVisible())
        assert.equal(await quick.innerText(), hold)
        assert(await quick.evaluate((el) => el.getBoundingClientRect().right <= innerWidth))
      } else assert.equal(await quick.count(), 0)
    }
    if (referencesOnly) {
      const kept = page.locator("details.keptItems")
      assert(await kept.evaluate((el) => el.open))
      assert.equal(await kept.locator(".file").count(), references.length)
      assert.equal(await page.getByRole("checkbox").count(), 0)
      assert.equal(await kept.locator(".rowAction").count(), 0)
      for (const f of references) {
        const note = row(f).locator(".findingReason")
        await note.waitFor()
        await note.scrollIntoViewIfNeeded()
        const explanation = (await note.innerText()).trim()
        assert(explanation.length > 4)
        if (f.id === "peer") {
          assert.equal(
            explanation,
            english ? "May be used by another app" : "Peut être utilisé par une autre appli",
          )
          assert(!explanation.includes(sister.name))
        }
        records.push({ id: f.id, explanation })
      }
      await shot("only")
    } else if (name === "locked") {
      const locked = deep.hits.filter((f) => !f.movable && f.category !== "Référence système")
      assert.equal(locked.length, 7)
      if (!before) {
        const kept = page.locator("details.keptItems")
        const summary = kept.locator("summary")
        assert.equal(await kept.getAttribute("open"), null)
        const title = await summary.innerText()
        assert(title.includes("7 éléments conservés"))
        assert(title.includes("Rien à faire ici. Ne les supprimez pas manuellement."))
        assert(title.includes("Voir pourquoi"))
        await summary.click()
      }
      await checkbox(hit(folder)).click()
      for (const [index, f] of locked.entries()) {
        assert.equal(await checkbox(f).count(), 0)
        await inspect(row(f), f, null, "reason-" + index, index % 2 ? "dots" : "right")
        await copyFromMenu(f)
        assert(await checkbox(hit(folder)).isChecked())
      }
    } else if (name === "windows") {
      const sibling = hit(folder)
      await checkbox(sibling).click()
      await inspect(row(windows), windows, remove, "menu")
      {
        await send(windows, remove)
        await page.getByText("Retrait interrompu · conservé", { exact: true }).waitFor()
        assert(await checkbox(sibling).isChecked())
        await shot("denied")
        await open(row(windows), windows, "Réessayer", "dots", "retry")
        await dismiss()
      }
    } else {
      const quick = name.startsWith("quick-")
      const data = name.endsWith("key") ? key : folder
      const target = hit(data)
      const other = hit(data === folder ? key : folder)
      assert(target.movable && !target.systemBin)
      if (!quick || before) await checkbox(other).click()
      assert.equal(await checkbox(target).isChecked(), false)
      if (quick) {
        if (!before) await checkbox(target).click()
        await shot("row")
        await send(target, hold, before ? row(target).locator(".rowAction") : button("Supprimer la sélection"))
      } else {
        await inspect(row(target), target, hold, "menu", name === "key" ? "dots" : "right")
        assert(await checkbox(other).isChecked())
        await send(target, hold)
      }
      if (cancel) {
        if (typeof fixture.cancelled === "string") {
          await page.getByText(fixture.cancelled, { exact: true }).waitFor()
        } else {
          assert.deepEqual(fixture.cancelled, { cancelled: true, done: [], denied: [], errors: [] })
          await page.locator(".overlay").waitFor({ state: "hidden" })
          assert.equal(await page.getByText("Éléments non déplacés", { exact: true }).count(), 0)
          assert.equal(await page.getByText("Opération annulée.", { exact: true }).count(), 0)
        }
        await row(target).waitFor()
        assert(await checkbox(other).isChecked())
        await shot("declined")
      } else {
        await row(target).waitFor({ state: "detached" })
        if (!before) await button("Détails").click()
        await row(other).waitFor()
        assert.equal(await checkbox(other).isChecked(), before || !quick)
        await button("Récupération").click()
        const [saved] = data.vault
        assert.equal(data.vault.length, 1)
        await rows.first().waitFor()
        assert.equal(await rows.count(), 1)
        if (quick) {
          await send(saved, restore, rows.first().locator(".rowAction"))
        } else {
          await inspect(rows.first(), saved, restore, "restore")
          await send(saved, restore)
        }
        await page
          .getByText("Aucun élément à restaurer", {
            exact: true,
          })
          .waitFor()
        await shot("restored")
      }
    }
    await check()
    const { commands, changes, copies } = await state()
    report.cases.push({ name, records, commands, changes, copies: copies.length })
    console.log(
      name,
      records.length,
      referencesOnly ? "reasons," : "menus,",
      changes.length,
      "mocked actions",
    )
  } catch (e) {
    console.error(
      name,
      issues,
      (await state())?.errors,
      (await page.locator("body").innerText()).slice(-900),
    )
    throw e
  } finally {
    await page.close()
  }
}

;(async () => {
  const browser = await chromium.launch({ headless: true })
  try {
    for (const name of [
      "folder",
      "key",
      "locked",
      "windows",
      "cancel",
      "quick-folder",
      "quick-key",
      ...(before ? [] : ["references", "en-references"]),
    ])
      await replay(browser, name)
    fs.writeFileSync(path.join(out, "report.json"), JSON.stringify(report, null, 2) + "\n")
  } finally {
    await browser.close()
  }
})().catch((err) => {
  console.error(err)
  process.exitCode = 1
})
