const { chromium } = require("playwright"),
  fs = require("fs"),
  path = require("path"),
  assert = require("node:assert/strict")
const scale = Number(process.env.PLUME_QA_SCALE || 1)
const englishPreview = require("./language.cjs")
const updatesPreview = require("./updates.cjs")
const { skipFirstTutorial, tutorialPreview } = require("./tutorial.cjs")
assert([1, 1.25, 1.5].includes(scale))
const out = path.join(
  __dirname,
  "output/playwright",
  scale === 1 ? "" : "dpi" + Math.round(100 * scale),
)
fs.mkdirSync(out, { recursive: true })
;(async () => {
  const b = await chromium.launch({ headless: true })
  try {
    const p = await b.newPage({
      deviceScaleFactor: scale,
      viewport: { width: 1216, height: 780 },
      locale: "fr-FR",
    })
    assert.equal(await p.evaluate(() => window.devicePixelRatio), scale)
    const errors = []
    p.on("pageerror", (e) => errors.push(String(e)))
    p.setDefaultTimeout(10000)
    await p.route("http://plume.test/**", (r) => {
      let name = new URL(r.request().url()).pathname
      if (name === "/") name = "/index.html"
      const f = path.join(__dirname, "../dist", name)
      return fs.existsSync(f) ? r.fulfill({ path: f }) : r.abort()
    })
    await p.addInitScript(([previousPatch, nextPatch]) => {
      // Only demo data differs between the two screenshot sets.
      const english = JSON.parse(localStorage.getItem("prefs") || "{}").language === "en"
      const profile = english ? "C:\\Users\\Demo" : "C:\\Profil"
      const apps = [
        "Atlas Studio",
        "Boreal Notes",
        "Cadence Audio",
        "Cobalt Agenda",
        "Dune Browser",
        english ? "Ember Editor" : "Éditeur Pixel",
        "Fjord",
        "Flux Video Editor",
        "Halo Desktop",
        "Iris Capture",
        "Kite",
        "Lumen",
        "Mistral Photo",
        "Nexa Drive",
        "Onyx",
        "Papier",
        "Quartz",
        "Radar",
        "Sable",
        "Tempo",
        "Vega",
        "Watt",
        "Zéphyr",
        english
          ? "Unusually long application name for a small window x86"
          : "Un programme avec un nom exceptionnellement long pour la largeur de la fenêtre x86",
      ].map((name, i) => ({
        name,
        id: "app" + i,
        website: i === 3 ? "agenda.example.org" : "",
        comments: i === 3 ? (english ? "Home edition" : "Édition familiale") : "",
        kind: i % 4 === 2 ? "Store" : i % 3 ? "EXE" : "MSI",
        publisher: [
          "Atlas Labs",
          "Boreal",
          "Studio Cadence",
          english ? "Cobalt Labs" : "Atelier Cobalt",
          "Dune Software",
          english ? "Ember Tools" : "Atelier Pixel",
          "Fjord",
          "Flux Studio",
          "Halo",
          "Iris",
        ][i % 10],
        version: [2, 1, 3, 1, 12, 4, 6, 6, 8, 7][i % 10] + "." + i + ".0",
        location: "C:\\Program Files\\" + (i === 3 || i === 4 ? "Cobalt Suite" : name),
        shared: i === 3 ? "Dune Browser" : i === 4 ? "Cobalt Agenda" : undefined,
        scope: "PC",
        when: "2026-" + String(11 - (i % 10)).padStart(2, "0") + "-0" + (1 + (i % 8)),
        bytes: i === 6 ? 0 : [326, 65, 1120, 13, 342, 112, 0, 2302, 331, 88][i % 10] * 1048576,
        protected: i === 5 || i === 23,
        missing: i === 23,
        canHide: i === 23,
        repairable: i === 0,
        icon: "",
        key: "HKLM\\Software\\Demo\\" + name,
        uninstall: "C:\\Program Files\\" + name + "\\unins.exe",
      }))
      const hits = [
        {
          id: "1",
          name: "Atlas Studio",
          path: profile + "\\AppData\\Roaming\\Atlas Studio",
          movable: true,
          category: "Dossier",
          bytes: 14512977,
          note: "Nom exact · peut contenir des données personnelles",
        },
        {
          id: "2",
          name: "Atlas Studio",
          path: "HKCU\\Software\\Atlas Studio",
          movable: false,
          category: "Registre",
          note: "2 valeurs · lecture seule",
          bytes: 0,
        },
      ]
      const shortcutHits = [
        {
          ...hits[0], id: "verified", category: "Raccourci", name: "Boreal Notes.lnk",
          path: profile + "\\Desktop\\Boreal Notes.lnk", bytes: 530,
          digest: "a1".repeat(32), note: "Raccourci vérifié",
        },
        {
          ...hits[0], id: "sharedLink", category: "Raccourci", name: "Boreal Notes.lnk",
          path: "C:\\Users\\Public\\Desktop\\Boreal Notes.lnk", bytes: 530,
          movable: false, note: "Raccourci commun aux comptes Windows · lecture seule",
        },
      ]
      const machineKeyHits = [
        {
          ...hits[1], id: "personal", name: "Boreal Notes", movable: true,
          path: "HKCU\\Software\\Boreal Notes", note: "Clé utilisateur · renommage réversible",
        },
        {
          ...hits[1], id: "nativeKey", name: "Boreal Notes", movable: true,
          path: "HKLM\\Software\\Boreal\\Boreal Notes",
          digest: "ab".repeat(32), note: "Clé de l’application vérifiée",
        },
        {
          ...hits[1], id: "wowKey", name: "Boreal Notes", movable: false,
          path: "HKLM\\Software\\WOW6432Node\\Boreal Notes",
          note: "Clé non prise en charge.",
        },
        {
          ...hits[1], id: "nameOnly", name: "Boreal Notes", movable: false,
          path: "HKLM\\Software\\Boreal Notes", note: "Propriétaire de la clé non confirmé",
        },
      ]
      const reviewHits = [
        {
          ...hits[0], id: "ordinary", name: "Boreal Notes",
          note: "Cache de l’application", digest: "profile-v1:" + "c".repeat(64), safety: { bulk: true, hash: "d".repeat(64) },
          path: profile + "\\AppData\\Local\\Boreal Notes",
        },
        {
          ...hits[0], id: "profile", name: "Boreal Notes", reviewed: true,
          path: profile + "\\AppData\\Roaming\\Boreal Notes",
          note: "Dossier de l’application · quarantaine",
        },
        {
          ...hits[0], id: "machine", name: "Boreal Notes", reviewed: true, systemBin: true,
          path: "C:\\Program Files\\Boreal Notes",
          note: "Corbeille Windows · autorisation possible",
        },
        {
          ...hits[1], id: "locked", name: "Boreal Notes",
          path: "HKCU\\Software\\Classes\\BorealNotes.txt",
        },
      ]
      // Synthetic app icons stand in for native PE and Store resources. QA only.
      const icons = {}
      const palettes = [
        ["#3768de", "#a5dcff"],
        ["#8b4ac6", "#efd3ff"],
        ["#24252f", "#ffa84c"],
        ["#10785a", "#a7fce1"],
        ["#d35c2e", "#ffe484"],
        ["#e95f82", "#ffcfcf"],
        ["#17569c", "#87eee2"],
        ["#64246e", "#ffa1db"],
      ]
      const glyphs = [
        "M6 36 23 7l19 29H32L23 22 15 36Z",
        "M12 9h23v30H12z M16 15v2h15v-2z M16 21v2h12v-2z M16 27v2h9v-2z",
        "M6 20h4v11H6z M14 13h4v23h-4z M22 7h4v34h-4z M30 12h4v23h-4z M38 20h4v11h-4z",
        "M8 28h8v10H8z M20 20h8v18h-8z M32 9h8v29h-8z",
        "M24 7a17 17 0 1 1-17 17A20 20 0 0 0 24 7 M22 17a8 8 0 1 0 10 10Z",
        "M8 8h13v13H8z M26 8h13v13H26z M8 26h13v13H8z M27 26h12v13H27z",
        "M5 35 17 14l6 10 7-14 14 25Z",
        "M10 10h19v28H10z M32 19l9-6v22l-9-6Z",
      ]
      for (let i = 0; i < apps.length; i++) {
        const [bg, ink] = palettes[i % 8]
        const img =
          '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect x="1" y="1" width="46" height="46" rx="' +
          (i % 3 === 1 ? 20 : 11) +
          '" fill="' +
          bg +
          '"/><path fill-rule="evenodd" d="' +
          glyphs[(i + Math.floor(i / 8) * 3) % 8] +
          '" fill="' +
          ink +
          '"/></svg>'
        icons[apps[i].id] = "data:image/svg+xml;base64," + btoa(img)
      }
      window.calls = []
      window.apps = apps
      window.removed = []
      const removals = new Set()
      function removed(id) {
        removals.add(id)
        const receipt = "receipt-" + id
        window.removed.unshift({ app: { ...apps.find((a) => a.id === id) }, receipt })
        return { gone: true, restart: false, receipt }
      }
      Object.defineProperty(navigator, "clipboard", {
        value: {
          writeText: async (value) => {
            window.copied = value
          },
        },
      })
      let saved = []
      window.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
        invoke: async (cmd, opt) => {
          window.calls.push({ cmd, opt })
          if (cmd === "set_dialog_theme") {
            if (typeof opt.dark !== "boolean") throw "invalid theme"
            window.nativeDark = opt.dark
            return
          }
          if (cmd === "set_language") {
            if (window.simulate === "language-error") throw "unavailable"
            if (!["fr", "en"].includes(opt.language)) throw "invalid language"
            window.nativeLanguage = opt.language
            return
          }
          if (cmd === "check_update") {
            if (window.simulate === "update-signature") throw "signature"
            if (window.simulate !== "update-available") return null
            return {
              version: nextPatch,
              previous: [{
                version: previousPatch,
                fr: ["Le scan est plus rapide."],
                en: ["Scans are faster."],
              }],
              fr: ["Un détail corrigé."],
              en: ["One fix."],
              size: 12345678,
              preview: true,
            }
          }
          if (cmd === "install_update") return false // Native confirmation cancelled.
          if (cmd === "plugin:window|is_minimized") {
            if (window.failWindowCheck) throw new Error("Window unavailable")
            return !!window.minimized
          }
          if (cmd === "plugin:window|unminimize") {
            window.minimized = false
            return
          }
          if (cmd === "plugin:window|request_user_attention") return
          if (
            cmd === "tool" &&
            [
              "riot-vanguard",
              "battle-net-fr",
              "battle-net-en",
              "adobe-creative-cloud",
              "ea-app",
              "ubisoft-connect",
              "adobe-apps",
              "programs",
              "mcafee-uninstall",
              "norton-uninstall",
              "autodesk-uninstall",
            ].includes(opt.id)
          )
            return
          if (cmd === "uninstall") {
            if (window.simulate === "success" && opt.id === "app1") return removed(opt.id)
            if (window.simulate === "inventory-error") {
              window.failInventory = true
              return removed(opt.id)
            }
            if (window.simulate === "batch") {
              if (opt.id === "app2") throw "Désinstallation annulée."
              return removed(opt.id)
            }
            if (window.simulate === "replacement") {
              apps[1] = { ...apps[1], name: "Nouvelle application", version: "5.0" }
              return { gone: true, restart: false, receipt: "old-receipt" }
            }
            if (window.simulate === "missing-receipt") {
              removals.add(opt.id)
              return { gone: true, restart: false }
            }
            if (window.simulate === "pending")
              return new Promise((resolve) => {
                window.finishMock = () => resolve({ gone: true, restart: false })
              })
            if (window.simulate === "restart") return { gone: true, restart: true }
            if (window.simulate === "decline") throw "Désinstallation annulée."
            if (window.simulate === "cancel") throw new Error("Operation cancelled by user")
            if (window.simulate === "present")
              return { gone: false, restart: false, pending: "trial-" + opt.id }
            throw new Error("Unexpected uninstall")
          }
          if (cmd === "recheck_uninstall") {
            if (opt.pending !== "trial-" + opt.id) throw "Invalid reference"
            if (window.recheck === "expired") throw "Vérification expirée. Actualisez la liste des applications."
            if (window.recheck === "success") return removed(opt.id)
            return { gone: false, restart: false, pending: opt.pending }
          }
          if (cmd === "scan" && opt.preview)
            return { hits: [{ ...hits[0], path: profile + "\\AppData\\Roaming\\Boreal Notes", movable: false }], incomplete: [] }
          if (cmd === "watch_state")
            return { active: window.watchActive ?? null, report: window.watchReport ?? null }
          if (cmd === "watch_start") {
            if (window.watchActive) throw new Error("Un suivi est déjà en cours.")
            window.watchActive = {
              startedAt: "14/12/2026 10:58:42",
              scanned: 4128,
              partial: false,
            }
            return window.watchActive
          }
          if (cmd === "watch_cancel") {
            window.watchActive = null
            return
          }
          if (cmd === "watch_verify") {
            if (!window.watchReport || window.watchReport.id !== opt.id) throw "Rapport périmé."
            window.watchReport = {
              ...window.watchReport,
              id: "measurement-2",
              verification: {
                checkedAt: "14/12/2026 11:15:12",
                partial: true,
                states: ["absent", "absent", "unknown", "absent", "present", null, null],
              },
            }
            return window.watchReport
          }
          if (cmd === "watch_finish") {
            if (!window.watchActive) throw new Error("Aucun suivi en cours.")
            if (window.failWatch) {
              window.failWatch = false
              throw "Mesure indisponible."
            }
            window.watchReport = {
              id: "measurement-1",
              before: window.watchActive,
              after: { startedAt: "14/12/2026 11:00:12", scanned: 4131, partial: true },
              added: 5,
              changed: 1,
              removed: 1,
              truncated: false,
              items: [
                [
                  "registration",
                  "added",
                  "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Boreal Notes",
                ],
                ["directory", "added", profile + "\\AppData\\Local\\Programs\\Boreal Notes"],
                [
                  "file",
                  "added",
                  profile + "\\AppData\\Local\\Programs\\Boreal Notes\\boreal.exe",
                  8522120,
                ],
                [
                  "file",
                  "added",
                  profile + "\\AppData\\Local\\Programs\\Boreal Notes\\unins000.exe",
                  1938240,
                ],
                ["registry", "added", "HKCU\\Software\\Boreal Notes"],
                [
                  "registry",
                  "changed",
                  "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                ],
                [
                  "file",
                  "removed",
                  profile +
                    "\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Boreal Starter.lnk",
                  2688,
                ],
              ].map(([kind, change, path, bytes = 0]) => ({ kind, change, path, bytes })),
            }
            window.watchActive = null
            return window.watchReport
          }
          if (cmd === "export_list") return "Rapport enregistré."
          if (cmd === "diagnostic_mode") return location.search === "?diagnostic=1"
          if (cmd === "pick_target")
            return {
              name: "StudioPlume",
              token: opt.executable ? "choice-exe" : "choice-folder",
              path:
                "C:\\Profil\\AppData\\Local\\Programs\\StudioPlume" +
                (opt.executable ? "\\Studio.exe" : ""),
            }
          if (cmd === "startup_files") return []
          if (cmd === "inspect_install") return { bytes: 54525952, partial: false }
          if (cmd === "checkpoint") throw new Error("Point refusé pour le test")
          if (cmd === "change_files") {
            if (opt.purge) {
              const rows = saved.filter((it) => opt.ids.includes(it.id))
              if (!opt.restore || rows.length !== opt.ids.length || rows.some((it) => it.restoreOnly))
                throw new Error("Unexpected permanent deletion")
              if (window.purgeDemo === "cancel") return { done: [], denied: [], errors: [], cancelled: true }
              if (window.purgeDemo === "failed")
                return { done: [], errors: ["Suppression impossible. L’élément reste en quarantaine."] }
              saved = saved.filter((it) => !opt.ids.includes(it.id))
              return { done: opt.ids, errors: [] }
            }
            if (window.machineKeyDemo) {
              const rows = (opt.restore ? saved : machineKeyHits).filter(it => opt.ids.includes(it.id))
              if (opt.purge || rows.length !== opt.ids.length || rows.some(it => !opt.restore && !it.movable))
                throw new Error("Unexpected registry selection")
              if (window.machineKeyDemo === "cancel") return { done: [], denied: [], errors: [], cancelled: true }
              if (window.machineKeyDemo === "partial" && opt.restore && rows.length === 2) {
                saved = rows.slice(1)
                return { done: [rows[0].id], denied: [], errors: [], cancelled: true }
              }
              if (window.machineKeyDemo === "failed")
                return { done: [], errors: ["Windows a refusé la modification. La clé reste en place."] }
              saved = opt.restore ? [] : rows.map(it => ({
                ...it, id: "saved-" + it.id, date: "15/12/2026 10:30", restoreOnly: true, movable: false,
              }))
              return { done: opt.ids, errors: [] }
            }
            if (opt.restore) saved = []
            else if (window.shortcutDemo === "cancel") return { done: [], denied: [], errors: [], cancelled: true }
            else if (window.reviewDemo) {
              const rows = reviewHits.filter((row) => opt.ids.includes(row.id))
              if (opt.purge || rows.length !== opt.ids.length || rows.some((row) => !row.movable))
                throw new Error("Unexpected review selection")
              window.binned = rows.filter((row) => row.systemBin).map((row) => row.id)
              saved = rows
                .filter((row) => !row.systemBin)
                .map((row) => ({ ...row, date: "14/12/2026 10:30" }))
            } else
              saved = (window.shortcutDemo ? shortcutHits : hits)
                .filter((it) => opt.ids.includes(it.id))
                .map((it) => ({ ...it, date: "14/12/2026 10:30", restoreOnly: !!window.shortcutDemo }))
            return { done: opt.ids, errors: [] }
          }
          if (cmd === "inventory_list") {
            if (!opt.store && window.failInventory) {
              window.failInventory = false
              throw "Lecture impossible."
            }
            if (!opt.store && window.holdRefresh) {
              window.holdRefresh = false
              await new Promise((resolve) => {
                window.releaseRefresh = resolve
              })
            }
            return apps
              .filter((a) => !removals.has(a.id) && (a.kind === "Store") === opt.store)
              .map((a) => ({ ...a }))
          }
          if (cmd === "scan" && window.failNextScan) {
            window.failNextScan = false
            throw "Analyse interrompue."
          }
          if (cmd === "rendered") return
          if (cmd === "app_icons") {
            const result = {}
            for (const id of opt.ids) {
              if (!icons[id]) continue
              if (icons[id].startsWith("data:image/svg")) {
                const image = new Image()
                image.src = icons[id]
                await image.decode()
                const canvas = document.createElement("canvas")
                canvas.width = canvas.height = 96
                canvas.getContext("2d").drawImage(image, 0, 0, 96, 96)
                icons[id] = canvas.toDataURL("image/png")
              }
              result[id] = icons[id]
            }
            return result
          }
          if (cmd === "scan" && opt.query === "SlowMock")
            return new Promise((_, reject) => {
              window.cancelMock = () => reject("Analyse annulée.")
            })
          if (cmd === "cancel_scan") return window.cancelMock()
          if (cmd === "scan" && opt.query === "EmptyMock" && opt.mode === "deep")
            return { hits: [], incomplete: [] }
          if (cmd === "scan" && opt.query === "PolarisNotes 3.12.4-127")
            return {
              incomplete: [],
              hits: [
                {
                  ...hits[0],
                  path: profile + "\\AppData\\Roaming\\PolarisNotes",
                  movable: false,
                  note: "Profil possible · lecture seule",
                },
              ],
            }
          if (cmd === "scan" && opt.query === "StudioPlume") {
            return {
              incomplete: [],
              hits: [
                { ...hits[1], path: "HKCU\\Software\\Classes\\StudioPlume.pdf" },
                {
                  ...hits[0],
                  category: "Copie du désinstalleur",
                  path: "C:\\Temp\\StudioPlume-unins.exe",
                },
                ...Array.from({ length: 40 }, (_, i) => ({
                  ...hits[1],
                  id: "shared" + i,
                  movable: i === 0, // A contradictory flag must never enable a shared value.
                  path:
                    "HKCU\\Software\\Classes\\.ext" +
                    i +
                    "\\OpenWithProgids → StudioPlume.ext" +
                    i,
                  category: "Valeur de registre",
                  note: "Association partagée · lecture seule",
                })),
              ],
            }
          }
          if (cmd === "scan" && (window.reviewDemo || window.directDemo) && opt.receipt === "receipt-app1" && opt.mode === "deep") {
            const rows = window.directDemo
              ? reviewHits.map(row => row.id === "profile" ? { ...row, reviewed: false, systemBin: false } : row)
              : reviewHits
            return { hits: rows, incomplete: [], localFolders: ["ordinary"] }
          }
          if (cmd === "scan" && window.shortcutDemo && opt.receipt === "receipt-app1" && opt.mode === "deep")
            return { hits: shortcutHits, incomplete: [] }
          if (cmd === "scan" && window.machineKeyDemo && opt.receipt === "receipt-app1" && ["standard", "deep"].includes(opt.mode)) {
            const rows = machineKeyHits.map(it => window.machineKeyDemo === "cancel" && it.id === "nativeKey"
              ? { ...it, note: "Clé de l’application vérifiée · autorisation Windows" }
              : it)
            return { hits: rows, incomplete: [] }
          }
          if (cmd === "scan" && window.selectionDemo === "kept" && opt.receipt === "receipt-app1" && opt.mode === "standard")
            return { hits: machineKeyHits.filter(it => it.id === "nameOnly"), incomplete: [] }
          if (cmd === "scan" && window.selectionDemo && opt.receipt === "receipt-app1" && opt.mode === "deep") {
            return {
              incomplete: [],
              localFolders: ["local"],
              hits: [
                { ...hits[0], id: "prefs", name: "Boreal Notes", path: profile + "\\AppData\\Roaming\\Boreal Notes" },
                { ...hits[0], id: "local", name: "Boreal Notes", note: "Cache de l’application", digest: "profile-v1:" + "c".repeat(64), safety: { bulk: true, hash: "d".repeat(64) }, path: profile + "\\AppData\\Local\\Boreal Notes", bytes: 3058291 },
                { ...hits[1], id: "key", name: "Boreal Notes", path: "HKCU\\Software\\Boreal Notes", movable: true, note: "Clé utilisateur · renommage réversible" },
                { ...hits[1], id: "assoc", name: "Boreal Notes", path: "HKCU\\Software\\Classes\\.boreal\\OpenWithProgids → BorealNotes", category: "Valeur de registre", note: "Association partagée · lecture seule" },
              ],
            }
          }
          if (cmd === "scan" && removals.has(opt.id) && opt.id === "app1") {
            if (opt.mode === "standard") return { hits: [], incomplete: [] }
            return {
              incomplete: [],
              hits: [
                {
                  ...hits[0],
                  category: "Programme local",
                  name: "Boreal Notes",
                  path: profile + "\\AppData\\Local\\Programs\\Boreal Notes",
                  movable: opt.mode === "force",
                  note:
                    opt.mode === "force"
                      ? "Retrait manuel · programme de la session"
                      : "Programme local · lecture seule",
                },
                {
                  ...hits[1],
                  name: "Boreal Notes",
                  path: "HKCU\\Software\\Classes\\BorealNotes.txt",
                  note: "Association de fichiers · lecture seule",
                },
                {
                  ...hits[1],
                  id: "3",
                  name: "Boreal Notes",
                  category: "Valeur de registre",
                  path: "HKCU\\Software\\Classes\\.txt\\OpenWithProgids → BorealNotes.txt",
                  note: "Association partagée · lecture seule",
                },
              ],
            }
          }
          if (cmd === "scan" && window.systemTest && opt.mode === "deep") {
            const labels = ["Services Windows", "Pilotes Windows", "Planificateur de tâches"]
            return {
              incomplete: ["Tâches planifiées"],
              hits: [
                ...hits,
                ...labels.map((path, i) => ({
                  ...hits[1],
                  id: "sys" + i,
                  category: "Référence système",
                  path,
                  movable: false,
                  partial: i === 2,
                  note: "1 référence · lecture seule",
                })),
              ],
            }
          }
          if (cmd === "scan") return { hits, incomplete: [] }
          if (cmd === "vault") return saved
          if (cmd === "recent_removals") return structuredClone(window.removed)
          if (cmd === "history") return window.sampleHistory ?? []
          if (cmd === "startup_list")
            return [
              {
                id: "1",
                name: "Boreal Notes",
                command: "C:\\Program Files\\Boreal Notes\\boreal.exe",
                scope: "Session",
                parked: false,
                blocked: false,
                writable: true,
              },
            ]
          if (cmd === "identify")
            return {
              path: apps[0].location,
              ids: window.ambiguous ? ["app0", "app1"] : ["app0"],
            }
          throw new Error("unexpected command " + cmd)
        },
      }
    }, [1, 2].map(updatesPreview.patch))
    await p.goto("http://plume.test/")
    const btn = (name) => p.getByRole("button", { name, exact: true })
    async function checkPickerTheme(control, theme) {
      const colors = await control.evaluate((select) => {
        const field = getComputedStyle(select)
        const option = getComputedStyle(select.querySelector("option:not(:checked)"))
        return {
          root: getComputedStyle(document.documentElement).colorScheme,
          scheme: field.colorScheme,
          field: [field.backgroundColor, field.color],
          option: [option.backgroundColor, option.color],
        }
      })
      assert.equal(colors.root, theme)
      assert.equal(colors.scheme, theme)
      assert.deepEqual(colors.option, colors.field)
    }
    const issues = []
    let checked = 0
    async function audit(key) {
      if (!(await p.evaluate(() => !!window.axe)))
        await p.addScriptTag({ path: require.resolve("axe-core/axe.min.js") })
      const results = await p.evaluate(async () => {
        const v = await window.axe.run(document, {
          runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] },
        })
        return v.violations.map((o) => [
          o.id,
          o.nodes.length,
          o.nodes[0].target,
          o.nodes[0].failureSummary,
        ])
      })
      checked++
      if (results.length) issues.push([key, results])
    }
    const snap = async (label) => {
      if (await p.locator(".toast").count()) await p.locator(".toast").click()
      await p.waitForTimeout(220)
      await audit(label)
      await p.screenshot({ path: path.join(out, label + ".png") })
    }
    const check = async () => {
      // Wait for newly expanded rows and their scrollbar to finish layout.
      await p.evaluate(() => new Promise(resolve =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))))
      const bad = await p.evaluate(() =>
        Array.from(
          document.querySelectorAll("main, .grid, .row, .sheet, .browser, .item, .inspector"),
        )
          .map((e) => [e.className, e.scrollWidth, e.clientWidth])
          .filter(([, content, box]) => box + 3 < content),
      )
      assert.deepEqual(bad, [])
    }
    await skipFirstTutorial(p)
    await btn("Détails de Atlas Studio").waitFor()
    await p.waitForFunction(() => window.nativeDark === true && document.documentElement.style.colorScheme === "dark")
    await check()
    await snap("applications")
    await btn("Exporter la liste").click()
    await btn("Texte (.txt)").click()
    assert.equal(
      await p.evaluate(() => window.calls.find((c) => c.cmd === "export_list").opt.format),
      "txt",
    )
    await btn("Détails de Atlas Studio").focus()
    await p.keyboard.press("ArrowDown")
    assert(await btn("Détails de Boreal Notes").evaluate((e) => e === document.activeElement))
    await p.keyboard.press("Space")
    const box = p.getByRole("checkbox", { name: "Sélectionner Boreal Notes" })
    assert(await box.isChecked())
    await p.keyboard.press("Space")
    assert(!(await box.isChecked()))
    await p.keyboard.press("Enter")
    await btn("Fermer les détails").click()
    await btn("Détails de Atlas Studio").click({ button: "right" })
    await p.getByRole("menuitem", { name: "Afficher les détails" }).click()
    await btn("Fermer les détails").click()
    const atlas = btn("Détails de Atlas Studio")
    await atlas.focus()
    await p.keyboard.press("Shift+F10")
    await p.getByRole("menu", { name: "Atlas Studio" }).waitFor()
    await p.keyboard.press("ArrowUp")
    assert(
      await p
        .getByRole("menuitem", { name: "Désinstaller…" })
        .evaluate((b) => b === document.activeElement),
    )
    await p.keyboard.press("Escape")
    assert(await atlas.evaluate((b) => b === document.activeElement))
    await p.keyboard.press("Shift+F10")
    await p.keyboard.press("End")
    await p.keyboard.press("ArrowUp")
    await p.keyboard.press("Enter")
    await btn("Annuler").click()
    assert(!(await p.evaluate(() => window.calls.some((c) => c.cmd === "uninstall"))))
    const selectApp = (name) =>
      p.getByRole("checkbox", { name: "Sélectionner " + name, exact: true })
    await selectApp("Dune Browser").click()
    await selectApp("Flux Video Editor").click({ modifiers: ["Shift"] })
    assert(await selectApp("Fjord").isChecked())
    assert.equal(await p.getByRole("checkbox", { checked: true }).count(), 3)
    await btn("3 sélectionnées").click()
    await btn("Filtrer par état").click()
    await btn("Protégées").click()
    assert.equal(await p.locator(".entry").count(), 1)
    await btn("Détails de Éditeur Pixel").focus()
    await p.keyboard.press("Control+a")
    assert.equal(await p.getByRole("checkbox", { checked: true }).count(), 0)
    await btn("Filtrer par état").click()
    await btn("Désinstalleur absent").click()
    assert.equal(await p.locator(".entry").count(), 1)
    await btn("Filtrer par état").click()
    await btn("Dossier partagé").click()
    assert.equal(await p.locator(".entry").count(), 2)
    await btn("Détails de Cobalt Agenda").click()
    await p.getByText("Dossier partagé avec Dune Browser").waitFor()
    await check()
    await snap("partage")
    await btn("Fermer les détails").click()
    await btn("Retirer le filtre").click()
    await btn("Champ de recherche").click()
    await btn("Site web").click()
    await p.keyboard.type("agenda.example.org")
    assert.equal(await p.locator(".entry").count(), 1)
    await btn("Détails de Cobalt Agenda").click()
    await p.locator(".inspector summary").click()
    await p.getByText("Édition familiale").waitFor()
    await check()
    await btn("Fermer les détails").click()
    await btn("Effacer").click()
    await btn("Champ de recherche").click()
    await btn("Tous les champs").click()
    await btn("Détails de Boreal Notes").click({ modifiers: ["Shift"] })
    assert.equal(await p.getByRole("checkbox", { checked: true }).count(), 1)
    await btn("1 sélectionnée").click()
    await btn("Vue mosaïque").click()
    await check()
    await snap("mosaique")
    await btn("Vue liste").click()
    await btn("Détails de Atlas Studio").click()
    await check()
    await btn("Mesurer").click()
    await p.getByText("52 Mo", { exact: true }).waitFor()
    await btn("Réparer").waitFor()
    assert.equal(await btn("Réparer").getAttribute("title"), "Réparer avec Windows Installer")
    await snap("detail")
    const openOptions = async (name) => {
      await btn("Détails de " + name).click({ button: "right" })
      await p.getByRole("menuitem", { name: "Options de désinstallation" }).click()
    }
    await openOptions("Atlas Studio")
    await p.waitForTimeout(200)
    const restorePoint = p.getByRole("checkbox", { name: "Créer un point de restauration" })
    await restorePoint.waitFor()
    await p.getByText(/ne pourra pas restaurer les données/).waitFor()
    assert.equal(await p.getByRole("dialog").getByRole("note").count(), 0)
    assert.equal(await btn("Guide Riot").count(), 0)
    await snap("confirmation")
    await p.locator("label.pointRow").click()
    assert(await restorePoint.isChecked())
    await btn("Continuer").click()
    await p.getByText("Aucune désinstallation lancée.").waitFor()
    assert.equal(await p.evaluate(() => window.calls.some((x) => x.cmd === "uninstall")), false)
    await p
      .getByRole("dialog")
      .getByRole("button", { name: "Fermer", exact: true })
      .last()
      .click()
    await openOptions("Atlas Studio")
    await btn("Annuler").click()
    await btn("Rechercher les résidus").click()
    await p.getByText("Nom exact · peut contenir des données personnelles").waitFor()
    assert(await btn("Supprimer la sélection").isDisabled())
    await snap("residus")
    const row = p.locator(".findingResults .file.selectable").first()
    await row.locator("b").click()
    const moveSelected = btn("Supprimer la sélection")
    assert(await moveSelected.isEnabled())
    await btn("Registre").click()
    assert(await moveSelected.isDisabled())
    await btn("1 masqué · Afficher tout").click()
    assert(await moveSelected.isEnabled())
    assert.equal(await p.locator(".selectVisible").count(), 0)
    await row.locator("b").click()
    assert(await moveSelected.isDisabled())
    await p.locator(".findingResults .file.selectable").first().getByRole("checkbox").click()
    assert.equal(await p.locator(".findingResults .file.checked").count(), 1)
    await row.getByRole("button", { name: "Plus d’options" }).click()
    await p.getByRole("menuitem", { name: "Copier le chemin" }).click()
    assert.equal(await p.evaluate(() => window.copied), await row.locator("b").innerText())
    assert(await moveSelected.isEnabled())
    await btn("Effacer la sélection").click()
    await btn("Exporter la liste").click()
    await btn("Page web (.html)").click()
    const htmlRequest = await p.evaluate(
      () => window.calls.find((c) => c.cmd === "export_list" && c.opt.format === "html").opt,
    )
    assert.equal(htmlRequest.source, "results")
    assert.equal(htmlRequest.ids.length, 2)
    await btn("Exclure ce chemin").click()
    assert.equal(await p.getByRole("checkbox").count(), 0)
    await btn("Retirer l’exclusion").click()
    await p.getByRole("checkbox").last().click()
    assert(await btn("Supprimer la sélection").isEnabled())
    const exporter = btn("Exporter la liste")
    await exporter.click()
    await btn("Page web (.html)").focus()
    await p.keyboard.press("Escape")
    await btn("Page web (.html)").waitFor({ state: "hidden" })
    assert(await exporter.evaluate((b) => b === document.activeElement))
    assert(await p.getByRole("checkbox").last().isChecked())
    assert(await btn("Supprimer la sélection").isEnabled())
    await btn("Supprimer la sélection").click()
    await btn("Récupération").click()
    // Permanent deletion keeps the item on cancel or failure, then removes it.
    const heldRows = p.locator(".findingResults .file")
    await p.getByText(/en quarantaine$/).waitFor()
    assert.equal(await heldRows.count(), 1)
    const erase = btn("Supprimer définitivement")
    assert(await erase.isDisabled())
    await p.getByRole("checkbox").first().click()
    assert(await erase.isEnabled())
    await check()
    await snap("suppression-definitive")
    await p.evaluate(() => { window.purgeDemo = "cancel" })
    await erase.click()
    await p.waitForFunction(() => window.calls.some((c) => c.opt?.purge))
    assert.equal(await heldRows.count(), 1)
    assert(await p.getByRole("checkbox").first().isChecked())
    await p.evaluate(() => { window.purgeDemo = "failed" })
    await erase.click()
    await p.getByText("Suppression impossible. L’élément reste en quarantaine.", { exact: true }).waitFor()
    await p.keyboard.press("Escape")
    assert.equal(await heldRows.count(), 1)
    assert(await btn("Restaurer").isEnabled())
    await p.evaluate(() => { window.purgeDemo = "" })
    await erase.click()
    await p.getByText("Aucun élément à restaurer").waitFor()
    await p.evaluate(() => {
      window.sampleHistory = [
        { name: "Ivoire Mail 2.4", action: "Entrée retirée de Windows", date: "14/12/2026 10:15" },
        { name: "Polaris Music", action: "Entrée retirée de Windows", date: "13/12/2026 17:20" },
      ]
    })
    await btn("Résidus").click()
    await btn("Retour").click()
    const appLeftovers = btn("Résidus")
    const filesAndCaches = btn("Fichiers et caches")
    const appName = p.getByLabel("Nom de l’application")
    await appLeftovers.waitFor()
    await p.getByText("Ivoire Mail 2.4", { exact: true }).waitFor()
    assert.equal(await btn("Analyser").count(), 0)
    await check()
    assert.equal(await appName.isVisible(), false)
    await snap("residus-recents")
    const manual = p.locator("details.manual > summary")
    await btn("Outils").click()
    await filesAndCaches.click()
    await btn("Analyser").waitFor()
    assert.equal(await appName.count(), 0)
    assert.equal(
      await p.getByRole("button", { name: /^Documents récents Office/ }).getAttribute("title"),
      "Raccourcis locaux uniquement",
    )
    assert.equal(
      await p.getByRole("button", { name: /^Documents récents Windows/ }).getAttribute("title"),
      "Raccourcis uniquement",
    )
    assert.equal(await p.locator("button.cleanLine small").count(), 0)
    await check()
    await snap("fichiers-caches")
    await btn("Types de fichiers").click()
    await p.getByRole("checkbox", { name: ".bak" }).uncheck()
    await p.waitForTimeout(200)
    await audit("extensions")
    await checkPickerTheme(p.getByLabel("Ancienneté minimale"), "dark")
    await p.getByLabel("Ancienneté minimale").selectOption("90")
    await btn("Analyser").click()
    await btn("Réanalyser · F5").click()
    const retriedTemp = await p.evaluate(() =>
      window.calls.filter((c) => c.cmd === "scan" && c.opt.days === 90).map((c) => c.opt),
    )
    assert.equal(retriedTemp.length, 2)
    assert.deepEqual(retriedTemp[0], retriedTemp[1])
    assert.equal(await p.getByLabel("Mode de recherche").count(), 0)
    await btn("Retour").click()
    await btn("Analyser").waitFor()
    assert.equal(await appName.count(), 0)
    for (const text of [
      "Caches des navigateurs",
      "Documents récents Windows",
      "Documents récents Office",
    ]) {
      await p.locator("button.cleanLine").filter({ hasText: text }).click()
      await btn("Retour").click()
    }
    await appLeftovers.click()
    await manual.click()
    await appName.fill("SlowMock")
    await btn("Rechercher").click()
    await btn("Annuler").waitFor()
    await p.keyboard.press("Escape")
    await p.getByText("Analyse annulée.").waitFor()
    // A deep scan with no hits should not offer another deep scan.
    await appName.fill("EmptyMock")
    await p.getByLabel("Mode de recherche").selectOption("deep")
    await btn("Rechercher").click()
    await p.getByText("Aucun résidu trouvé").waitFor()
    assert.equal(await btn("Scanner en mode avancé").count(), 0)
    await btn("Retour").click()
    await manual.click()
    await btn("Choisir un fichier .exe").click()
    await p.getByText(/StudioPlume\\Studio\.exe/).waitFor()
    await p.getByLabel("Mode de recherche").selectOption("deep")
    await btn("Rechercher").click()
    await btn("Déplaçables").click()
    assert.equal(await p.locator(".results .file").count(), 1)
    assert.equal(await btn("Sauvegarder la clé en .reg").count(), 0)
    await p.keyboard.press("F5")
    await p.waitForFunction(
      () =>
        window.calls.filter((x) => x.cmd === "scan" && x.opt.target === "choice-exe").length ===
        2,
    )
    await btn("Retour").click()
    await manual.click()
    await btn("Choisir un dossier").click()
    await btn("Effacer la cible").click()
    assert(await btn("Rechercher").isDisabled())
    await btn("Choisir un dossier").click()
    await btn("Effacer la cible").waitFor()
    await p.getByLabel("Mode de recherche").selectOption("force")
    await p.getByLabel("Nom de l’application").fill("StudioPlumeX")
    assert.equal(await btn("Effacer la cible").count(), 0)
    await p.getByLabel("Nom de l’application").fill("StudioPlume")
    const nameMode = p.getByLabel("Mode de recherche")
    assert.equal(await nameMode.locator("option[value=force]").count(), 0)
    assert.equal(await nameMode.inputValue(), "deep")
    assert.equal(await p.getByText("Aucun désinstalleur ne sera lancé.").count(), 0)
    await btn("Rechercher").click()
    const nameResult = p.locator(".results .file").filter({ hasText: "StudioPlume-unins.exe" })
    await nameResult.getByRole("button", { name: "Plus d’options" }).click()
    const lockedMenu = p.locator(".findingMenu")
    assert.match(await lockedMenu.innerText(), /nom seul/)
    assert.equal(await lockedMenu.getByRole("menuitem").count(), 1)
    await p.keyboard.press("Escape")
    const sharedValues = p.locator(".results details.keptItems")
    await sharedValues.waitFor()
    assert.equal(await sharedValues.locator("summary").count(), 1)
    assert.equal(await sharedValues.evaluate((el) => el.open), true)
    await btn("Registre").click()
    assert.equal(await sharedValues.evaluate((el) => el.open), true)
    await sharedValues.getByText("41 éléments conservés", { exact: true }).waitFor()
    const associations = sharedValues.locator(".association")
    assert.equal(await associations.getByRole("button").count(), 40)
    assert.equal(
      await associations.getByRole("button", { name: "Plus d’options" }).count(),
      40,
    )
    assert.equal(await p.getByRole("checkbox").count(), 0)
    assert.equal(await btn("Sauvegarder la clé en .reg").count(), 1)
    assert.equal(await btn("Afficher dans l’Explorateur").count(), 0)
    await check()
    await p.getByLabel("Filtrer par chemin").fill("StudioPlume.ext17")
    assert.equal(await p.locator(".results .file").count(), 1)
    assert.equal(await btn("Sauvegarder la clé en .reg").count(), 0)
    assert.equal(await btn("Afficher dans l’Explorateur").count(), 0)
    await btn("Effacer").click()
    await btn("Fichiers").click()
    assert.equal(await p.locator(".results .file").count(), 1)
    assert.equal(await btn("Afficher dans l’Explorateur").count(), 1)
    assert.equal(await p.locator(".results .file > .lucide-file-text").count(), 1)
    const requests = await p.evaluate(() =>
      window.calls.filter((x) => x.cmd === "scan").map((x) => x.opt),
    )
    assert(
      requests.some((r) => r.days === 90 && r.types.length === 5 && !r.types.includes("bak")),
    )
    assert(requests.some((r) => r.query === "StudioPlume" && r.mode === "deep" && !r.target))
    assert(requests.filter((r) => r.target === "choice-exe").every((r) => r.mode === "deep"))
    for (const source of ["browsers", "office", "recent"])
      assert(requests.some((r) => r.source === source))
    await btn("Applications").click()
    await btn("Fermer les détails").click()
    await p.keyboard.press("Control+f")
    await p.keyboard.type("editeur")
    assert.equal(await p.locator(".entry").count(), 1)
    await btn("Effacer").click()
    await btn("Microsoft Store").click()
    assert.equal(await p.locator(".entry").count(), 6)
    await btn("Toutes").click()
    await btn("Taille").click()
    await btn("Colonnes").click()
    await btn("Vue compacte").click()
    await p.keyboard.press("Escape")
    await btn("Thème clair").click()
    await p.waitForFunction(() => window.nativeDark === false && document.documentElement.style.colorScheme === "light")
    await p.setViewportSize({ width: 930, height: 620 })
    await check()
    await snap("compact")
    await btn("Détails de Atlas Studio").click()
    await check()
    await snap("small")
    assert.equal(
      await p
        .locator(".grid.entry")
        .first()
        .evaluate((e) => e.offsetHeight),
      42,
    )
    await btn("Vue mosaïque").click()
    await check()
    await btn("Vue liste").click()
    await btn("Fermer les détails").click()
    await p.getByRole("checkbox").nth(1).click()
    await p.getByRole("checkbox").nth(2).click()
    await btn("Désinstaller").click()
    await btn("Annuler").click()
    for (const scenario of ["pending", "restart", "cancel", "present"]) {
      if (scenario !== "pending") {
        await p.getByRole("checkbox").nth(1).click()
        await p.getByRole("checkbox").nth(2).click()
      }
      await p.evaluate((s) => {
        window.simulate = s
        window.calls = []
      }, scenario)
      await btn("Désinstaller").click()
      await btn("Continuer").click()
      if (scenario === "pending") {
        await btn("Arrêter après celle-ci").click()
        await p.evaluate(() => window.finishMock())
      }
      const result = p.getByRole("dialog", { name: "Résultat" })
      await result.getByText("Une désinstallation non lancée.").waitFor()
      if (scenario === "restart") await result.getByText(/Redémarrage demandé/).waitFor()
      assert.equal(
        await p.evaluate(() => window.calls.filter((x) => x.cmd === "uninstall").length),
        1,
      )
      await result.getByRole("button", { name: "Fermer", exact: true }).last().click()
    }
    await btn("Identifier une application").click()
    await btn("Choisir un fichier .exe").click()
    await btn("Tout afficher").click()
    for (const n of [
      "Outils",
      "Démarrage",
      "Résidus",
      "Récupération",
      "Historique",
      "Outils",
      "Réglages",
    ]) {
      await btn(n).click()
      await p.waitForTimeout(170)
      if (n === "Démarrage") {
        await btn("Copier la commande").click()
        assert.equal(
          await p.evaluate(() => window.copied),
          "C:\\Program Files\\Boreal Notes\\boreal.exe",
        )
        await p.locator(".toast").click()
      }
      await audit(n)
      await check()
    }
    assert.equal(await p.getByRole("switch", { name: "Analyse automatique après désinstallation" }).count(), 0)
    assert.equal(await p.getByText("Windows x64 · MIT").count(), 0)
    await snap("reglages")
    await btn("À propos").click()
    await p.getByRole("dialog", { name: "À propos" }).waitFor()
    await p.getByText("Windows x64 · MIT").waitFor()
    await snap("a-propos")
    await p.keyboard.press("Escape")
    await p.getByRole("dialog").waitFor({ state: "hidden" })
    await btn("Gérer").click()
    await p
      .getByLabel("Chemin à exclure")
      .fill("C:\\Profil\\AppData\\Roaming\\Atlas Studio\\Projets")
    await btn("Ajouter").click()
    await p.waitForTimeout(200)
    await audit("exclusions")
    await btn("Fermer").click()
    await btn("Applications").click()
    await p.reload()
    await btn("Détails de Atlas Studio").waitFor()
    assert.equal(await p.locator("#shell.light.dense").count(), 1)
    await btn("Détails de Atlas Studio").click()
    await btn("Rechercher les résidus").click()
    await btn("Gérer les exclusions").waitFor()
    assert.equal(await p.getByRole("checkbox").count(), 0)
    await btn("Gérer les exclusions").click()
    await btn("Retirer l’exclusion").click()
    await btn("Fermer").click()
    assert.equal(await p.getByRole("checkbox").count(), 1)
    await btn("Applications").click()
    await btn("Détails de Boreal Notes").click()
    const scanCalls = () =>
      p.evaluate(() => window.calls.filter((c) => c.cmd === "scan").map((c) => c.opt))
    const complete = p.getByRole("dialog", { name: "Rechercher les résidus", exact: true })
    const option = (name) => complete.getByRole("button", { name, exact: true })
    const radio = (name) => complete.getByRole("radio", { name, exact: true })
    const advanced = async () => {
      await radio("Avancé").check()
      assert(await radio("Avancé").isChecked())
      await option("Scanner").click()
    }
    await p.evaluate(() => {
      window.calls = []
      window.simulate = "success"
      window.minimized = true
    })
    await btn("Désinstaller").click()
    await complete.waitFor()
    assert(await radio("Normal").isChecked())
    assert(!(await radio("Avancé").isChecked()))
    await option("Plus tard").waitFor()
    await check()
    await snap("choix-recherche")
    assert.deepEqual(await scanCalls(), [])
    assert.equal(await p.evaluate(() => window.minimized), false)
    await option("Scanner").click()
    const removed = p.getByRole("status").filter({ hasText: /Entrée retirée de Windows|Désinstallation terminée/ })
    const direct = p.locator(".directResults")
    const finish = direct.getByRole("button", { name: "Terminer", exact: true })
    const mode = p.getByLabel("Mode de recherche")
    await removed.waitFor()
    await direct.getByText("Aucun résidu trouvé").waitFor()
    assert.equal(await mode.count(), 0)
    assert.deepEqual((await scanCalls()).map((c) => c.mode), ["standard"])
    const suggest = direct.locator(".directBar button.primary")
    assert.equal(await suggest.innerText(), "Scanner en mode avancé")
    assert.equal(await btn("Scanner en mode avancé").count(), 1)
    assert.equal(await btn("Changer de mode").count(), 0)
    await finish.click()
    await btn("Détails de Atlas Studio").waitFor()
    assert.equal((await scanCalls()).length, 1)

    // The full scan picker, force mode and selection tools remain available via history.
    const recent = p.getByRole("button", { name: /^Boreal Notes .*Analyser$/ })
    const resumeDeep = async () => {
      await btn("Résidus").click()
      await recent.click()
      const resume = p.getByRole("dialog", { name: "Rechercher les résidus", exact: true })
      await advanced()
      await direct.waitFor()
      await btn("Détails").click()
      await mode.waitFor()
      assert.equal(await direct.count(), 0)
      assert.equal(await mode.inputValue(), "deep")
    }
    await resumeDeep()
    await checkPickerTheme(mode, "light")
    await p.getByText("Le dossier du programme n’a pas pu être vérifié.", { exact: true }).waitFor()
    await check()
    assert.equal(await p.getByRole("checkbox").count(), 0)
    await mode.selectOption("force")
    await p.locator(".keptItems:not([open]) summary").click()
    await p.getByText("Association partagée", { exact: true }).waitFor()
    assert(!/lecture seule/i.test(await p.locator(".results").innerText()))
    assert.equal(await p.getByRole("img", { name: "Conservé" }).count(), 2)
    assert.equal(await p.locator(".warningLine").count(), 0)
    await p.getByRole("checkbox").last().click()
    assert(await btn("Supprimer la sélection").isEnabled())
    await p.keyboard.press("F5")
    await p.waitForFunction(() => window.calls.filter((x) => x.cmd === "scan").length === 4)
    assert(await btn("Supprimer la sélection").isDisabled())
    await removed.waitFor()
    await check()
    await snap("apres-retrait")
    await p.locator(".findingResults .file.selectable").first().getByRole("checkbox").click()
    await check()
    await snap("selection-residus")
    await mode.selectOption("standard")
    await p.getByText("Aucun résidu trouvé").waitFor()
    assert.equal(await mode.inputValue(), "standard")
    const successCalls = await p.evaluate(() => window.calls)
    const scans = successCalls.filter((x) => x.cmd === "scan").map((x) => x.opt)
    assert.deepEqual(
      scans.map((x) => x.mode),
      ["standard", "deep", "force", "force", "standard"],
    )
    assert(
      scans.every(
        (x) =>
          x.id === "app1" &&
          x.receipt === "receipt-app1" &&
          x.query === null &&
          x.source === null,
      ),
    )
    assert.equal(successCalls.filter((x) => x.cmd === "uninstall").length, 1)
    assert(!successCalls.some((x) => x.cmd === "change_files"))
    await btn("Scanner en mode avancé").click()
    await p.getByText("Le dossier du programme n’a pas pu être vérifié.", { exact: true }).waitFor()
    assert.equal(await mode.inputValue(), "deep")
    assert.deepEqual((await scanCalls()).slice(5), [scans[1]])
    await btn("Retour").click()
    await recent.waitFor()
    assert.equal(await p.getByRole("dialog").count(), 0)
    await btn("Applications").click()
    await btn("Détails de Atlas Studio").waitFor()
    assert.equal(await btn("Détails de Boreal Notes").count(), 0)
    await btn("Détails de Cadence Audio").click()
    await btn("Rechercher les résidus").click()
    await mode.waitFor()
    assert.equal(await mode.locator("option[value=force]").count(), 0)
    assert.equal(await removed.count(), 0)
    await btn("Applications").click()
    await btn("Détails de Éditeur Pixel").click()
    await btn("Gérer dans Windows").waitFor()
    const options = btn("Options de recherche")
    for (const inside of [false, true]) {
      await options.click()
      await btn("Avancé").waitFor()
      if (inside) await btn("Avancé").focus()
      await p.keyboard.press("Escape")
      await btn("Avancé").waitFor({ state: "hidden" })
      assert(await options.evaluate((b) => b === document.activeElement))
      assert.equal(await options.getAttribute("aria-expanded"), "false")
      assert(await btn("Gérer dans Windows").isVisible())
    }
    await btn("Options de recherche").click()
    assert.equal(await btn("Retrait manuel").count(), 0)
    await btn("Avancé").click()
    await mode.waitFor()
    assert.equal(await mode.locator("option[value=force]").count(), 0)
    assert(
      await p.evaluate(() =>
        window.calls
          .filter((c) => c.cmd === "scan" && c.opt.id !== "app1")
          .every((c) => !("receipt" in c.opt)),
      ),
    )

    // Keep selections only for the same installation, including the other inventory source.
    const resetApps = async () => {
      await p.reload()
      await btn("Détails de Cadence Audio").waitFor()
      await btn("Détails de Atlas Studio").waitFor()
    }
    await resetApps()
    // Opening another app's details must never create a second uninstall target.
    await selectApp("Boreal Notes").click()
    await btn("Détails de Atlas Studio").click()
    assert.equal(await btn("Désinstaller").count(), 1)
    await p.locator(".batchName").filter({ hasText: /^Boreal Notes$/ }).waitFor()
    await p.evaluate(() => { window.simulate = "decline" })
    await btn("Désinstaller").click()
    await p.waitForFunction(() => window.calls.some(x => x.cmd === "uninstall"))
    assert.deepEqual(await p.evaluate(() => window.calls.filter(x => x.cmd === "uninstall").map(x => x.opt.id)), ["app1"])
    await resetApps()
    await selectApp("Atlas Studio").click()
    await selectApp("Boreal Notes").click()
    await selectApp("Cadence Audio").click()
    await btn("Détails de Boreal Notes").click()
    await p.evaluate(() => {
      window.apps[0].version = "11.0"
      window.apps[1].name = "Remplacement"
    })
    await p.keyboard.press("F5")
    await btn("Détails de Remplacement").waitFor()
    assert.equal(await p.locator(".inspector").count(), 0)
    assert(!(await selectApp("Remplacement").isChecked()))
    assert(!(await selectApp("Atlas Studio").isChecked()))
    assert(await selectApp("Cadence Audio").isChecked())
    await p.evaluate(() => {
      window.apps[2].protected = true
    })
    await p.keyboard.press("F5")
    await selectApp("Cadence Audio").waitFor({ state: "hidden" })
    await p.evaluate(() => {
      window.apps[2].protected = false
    })
    await p.keyboard.press("F5")
    await selectApp("Cadence Audio").waitFor()
    assert(!(await selectApp("Cadence Audio").isChecked()))
    await p.evaluate(() => {
      window.ambiguous = true
    })
    await btn("Identifier une application").click()
    await btn("Choisir un fichier .exe").click()
    await btn("Tout afficher").waitFor()
    assert.equal(await p.locator(".entry").count(), 2)
    assert.equal(await p.locator(".inspector").count(), 0)

    const result = p.getByRole("dialog", { name: "Résultat" })
    const startSingle = async (scenario, failScan = false) => {
      await resetApps()
      await p.evaluate(([s, fail]) => {
        window.simulate = s
        if (fail) {
          window.holdRefresh = true
          window.failNextScan = true
        }
      }, [scenario, failScan])
      await btn("Détails de Boreal Notes").click()
      await btn("Désinstaller").click()
    }
    await startSingle("success")
    await option("Plus tard").click()
    await complete.waitFor({ state: "hidden" })
    assert.deepEqual(await scanCalls(), [])
    assert(!(await p.evaluate(() => window.calls.some((c) => c.cmd === "change_files"))))
    await startSingle("success")
    await advanced()
    await removed.waitFor()
    await direct.getByText("Avancé", { exact: true }).waitFor()
    assert.equal(await mode.count(), 0)
    assert.equal(await direct.getByRole("checkbox").count(), 0)
    assert.deepEqual(await scanCalls(), [scans[1]])
    await finish.click()
    await btn("Détails de Atlas Studio").waitFor()
    // A profile must not join the verified Local folder and HKCU key in a bulk action.
    // Kept rows are not a cleanup action. Offer a single click without starting a scan.
    await startSingle("success")
    await p.evaluate(() => { window.selectionDemo = "kept" })
    await option("Scanner").click()
    await direct.locator(".directLocked[open]").waitFor()
    assert.equal(await suggest.innerText(), "Scanner en mode avancé")
    assert.equal(await btn("Changer de mode").count(), 0)
    assert.equal(await direct.getByRole("checkbox").count(), 0)
    await check()
    const [normal] = await scanCalls()
    assert.equal(normal.mode, "standard")
    await suggest.click()
    await direct.locator(".directGroup").first().waitFor()
    assert.deepEqual(await scanCalls(), [normal, { ...normal, mode: "deep" }])
    assert.equal(await btn("Scanner en mode avancé").count(), 0)
    assert.equal(await direct.getByRole("checkbox", { checked: true }).count(), 0)
    assert(await btn("Supprimer la sélection").isDisabled())
    await finish.click()
    await startSingle("success")
    await p.evaluate(() => { window.selectionDemo = true })
    await advanced()
    await direct.getByRole("heading", { name: /Fichiers et dossiers/ }).waitFor()
    await direct.getByRole("heading", { name: /Registre/ }).waitFor()
    const profile = direct.locator(".directRow").filter({ hasText: /Roaming/ })
    const removeSelected = btn("Supprimer la sélection")
    assert(await removeSelected.isDisabled())
    assert.equal(await direct.locator(".directRow").getByRole("checkbox").count(), 3)
    const allEligible = direct.getByRole("checkbox", { name: /Sélectionner les caches/ })
    await allEligible.click()
    assert.equal(await direct.locator(".directRow").getByRole("checkbox", { checked: true }).count(), 1)
    await direct.getByRole("checkbox", { name: /^HKCU/ }).click()
    assert.equal(await direct.locator(".directRow").getByRole("checkbox", { checked: true }).count(), 2)
    await direct.getByRole("checkbox", { name: /Désélectionner les caches/ }).click()
    assert.equal(await direct.locator(".directRow").getByRole("checkbox", { checked: true }).count(), 1)
    assert(await direct.getByRole("checkbox", { name: /^HKCU/ }).isChecked())
    await allEligible.click()
    assert(!(await profile.getByRole("checkbox").isChecked()))
    assert.equal(await direct.locator("details").evaluate((el) => el.open), false)
    assert.doesNotMatch(await direct.innerText(), /quarantaine|lecture seule|copier/i)
    await check()
    await snap("resultats-directs")
    await removeSelected.click()
    await direct.getByText("2 éléments supprimés", { exact: true }).waitFor()
    await direct.getByText("Restaurer", { exact: true }).waitFor()
    assert.deepEqual(
      await p.evaluate(() => window.calls.filter(c => c.cmd === "change_files").map(c => c.opt)),
      [{ ids: ["local", "key"], restore: false, purge: false, selection: true }],
    )
    await profile.waitFor()
    await finish.click()
    const cancelSilently = async (action, checkbox) => {
      const changes = () => p.evaluate(() => window.calls.filter(c => c.cmd === "change_files").length)
      const before = await changes()
      await action.click()
      await p.waitForFunction(n => window.calls.filter(c => c.cmd === "change_files").length > n, before)
      await p.locator(".overlay").waitFor({ state: "hidden" })
      await p.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))
      assert.equal(await changes(), before + 1)
      assert.equal(await p.getByText("Éléments non déplacés", { exact: true }).count(), 0)
      assert.equal(await p.getByText("Opération annulée.", { exact: true }).count(), 0)
      assert(await checkbox.isChecked())
      assert(await action.isEnabled())
    }
    // Only the verified user shortcut may leave its original location, and only reversibly.
    await startSingle("success")
    await p.evaluate(() => { window.shortcutDemo = "cancel" })
    await advanced()
    const links = direct.locator(".directGroup").filter({ hasText: "Fichiers et dossiers" })
    const shortcut = links.getByRole("checkbox", { name: "C:\\Profil\\Desktop\\Boreal Notes.lnk" })
    await shortcut.waitFor()
    assert(await removeSelected.isDisabled())
    await direct.locator("details.keptItems summary").click()
    await direct.getByText("Raccourci commun aux comptes Windows", { exact: true }).waitFor()
    assert.equal(await direct.locator(".keptItems").getByRole("checkbox").count(), 0)
    assert.equal(await allEligible.count(), 0)
    await shortcut.click()
    assert(await shortcut.isChecked())
    await snap("raccourcis-selection")
    await cancelSilently(removeSelected, shortcut)
    await p.evaluate(() => { window.shortcutDemo = "accept" })
    await removeSelected.click()
    await direct.getByText("1 élément supprimé", { exact: true }).waitFor()
    await btn("Restaurer").click()
    await p.locator(".findingResults .file").getByText(/Restauration uniquement/).waitFor()
    await p.locator(".findingResults .file").getByRole("checkbox").click()
    await snap("raccourcis-restauration")
    assert(await btn("Supprimer définitivement").isDisabled())
    await btn("Restaurer").click()
    await p.getByText("Aucun élément à restaurer", { exact: true }).waitFor()
    const linkRequest = { ids: ["verified"], restore: false, purge: false, selection: true }
    assert.deepEqual(
      await p.evaluate(() => window.calls.filter(c => c.cmd === "change_files").map(c => c.opt)),
      [linkRequest, linkRequest, { ids: ["verified"], restore: true, purge: false }],
    )
    // Machine keys are opt-in, even with valid ownership, backup and restore checks.
    await startSingle("success")
    await p.evaluate(() => { window.machineKeyDemo = "cancel" })
    await option("Scanner").click()
    const keyGroup = direct.locator(".directGroup").filter({ hasText: "Registre" })
    const userKey = keyGroup.getByRole("checkbox", { name: /^HKCU/ })
    const nativeKey = keyGroup.getByRole("checkbox", { name: /^HKLM\\Software\\Boreal\\/ })
    await nativeKey.waitFor()
    assert.equal(await btn("Scanner en mode avancé").count(), 0)
    assert.deepEqual((await scanCalls()).map(scan => scan.mode), ["standard"])
    assert.equal(await keyGroup.getByRole("checkbox").count(), 2)
    await keyGroup.getByText("Clé de l’application vérifiée · autorisation Windows", { exact: true }).waitFor()
    await direct.locator("details.keptItems summary").click()
    await direct.locator(".keptItems").getByText(/WOW6432Node/).waitFor()
    await direct.getByText("Plume ne peut pas vérifier à quelle application appartient ce réglage.").waitFor()
    assert.equal(await direct.locator(".keptItems").getByRole("checkbox").count(), 0)
    assert.equal(await allEligible.count(), 0)
    await userKey.click()
    assert(await userKey.isChecked())
    assert(!(await nativeKey.isChecked()))
    await check()
    await snap("cles-machine-groupe")
    await nativeKey.click()
    await userKey.click()
    assert(!(await userKey.isChecked()))
    assert(await nativeKey.isChecked())
    await snap("cles-machine-selection")
    await cancelSilently(removeSelected, nativeKey)
    await p.evaluate(() => { window.machineKeyDemo = "accept" })
    await removeSelected.click()
    await direct.getByText("1 élément supprimé", { exact: true }).waitFor()
    assert(await userKey.isVisible())
    await btn("Restaurer").click()
    const savedKey = p.locator(".findingResults .file")
    await savedKey.getByText(/Restauration uniquement.*HKLM\\Software\\Boreal\\/).waitFor()
    await savedKey.getByRole("checkbox").click()
    assert(await btn("Supprimer définitivement").isDisabled())
    await check()
    await snap("cles-machine-restauration")
    await p.evaluate(() => { window.machineKeyDemo = "cancel" })
    await cancelSilently(btn("Restaurer"), savedKey.getByRole("checkbox"))
    await p.evaluate(() => { window.machineKeyDemo = "failed" })
    await btn("Restaurer").click()
    await p.getByText("Éléments non déplacés", { exact: true }).waitFor()
    await p.getByText("Windows a refusé la modification. La clé reste en place.", { exact: true }).waitFor()
    await p.keyboard.press("Escape")
    assert(await savedKey.getByRole("checkbox").isChecked())
    await p.evaluate(() => { window.machineKeyDemo = "accept" })
    await btn("Restaurer").click()
    await p.getByText("Aucun élément à restaurer", { exact: true }).waitFor()
    const restoreRequest = { ids: ["saved-nativeKey"], restore: true, purge: false }
    const keyRequest = { ids: ["nativeKey"], restore: false, purge: false, selection: true }
    assert.deepEqual(
      await p.evaluate(() => window.calls.filter(c => c.cmd === "change_files").map(c => c.opt)),
      [keyRequest, keyRequest, restoreRequest, restoreRequest, restoreRequest],
    )
    // Completing a Normal cleanup should leave Finish and Restore, not another scan prompt.
    await startSingle("success")
    await p.evaluate(() => { window.machineKeyDemo = "accept" })
    await option("Scanner").click()
    await userKey.click()
    await nativeKey.click()
    await removeSelected.click()
    await direct.getByText("2 éléments supprimés", { exact: true }).waitFor()
    assert.equal(await suggest.innerText(), "Terminer")
    await btn("Restaurer").waitFor()
    assert.equal(await btn("Scanner en mode avancé").count(), 0)
    await btn("Détails").click()
    await mode.waitFor()
    assert.equal(await btn("Scanner en mode avancé").count(), 0)
    // The detailed view must also require an explicit choice, including keyboard navigation.
    await startSingle("success")
    await p.evaluate(() => { window.machineKeyDemo = "accept" })
    await option("Plus tard").click()
    await resumeDeep()
    const detailKeys = p.locator(".findingResults .file.selectable").filter({ hasText: /HKLM/ })
    await detailKeys.getByText("Clé de l’application vérifiée", { exact: true }).waitFor()
    assert.equal(await detailKeys.count(), 1)
    assert.equal(await detailKeys.locator(".rowAction").count(), 0)
    await detailKeys.locator(".findingMore").click()
    assert.deepEqual(await p.getByRole("menuitem").allInnerTexts(), ["Copier le chemin"])
    await p.keyboard.press("Escape")
    await detailKeys.getByRole("checkbox").press("Control+a")
    assert.equal(await detailKeys.getByRole("checkbox", { checked: true }).count(), 0)
    await detailKeys.getByRole("checkbox").click({ modifiers: ["Shift"] })
    assert.equal(await detailKeys.getByRole("checkbox", { checked: true }).count(), 0)
    const detailUserKey = p.locator(".findingResults .file.selectable").filter({ hasText: /HKCU/ }).getByRole("checkbox")
    assert.equal(await detailUserKey.isChecked(), false)
    await detailUserKey.click()
    await detailKeys.getByRole("checkbox").click()
    await check()
    await snap("cles-machine-detail")
    await btn("Supprimer la sélection").click()
    await detailKeys.waitFor({ state: "detached" })
    assert.deepEqual(
      await p.evaluate(() => window.calls.filter(c => c.cmd === "change_files").map(c => c.opt)),
      [{ ids: ["personal", "nativeKey"], restore: false, purge: false, selection: true }],
    )
    // A prior success still counts when a later confirmation is cancelled.
    await p.evaluate(() => { window.machineKeyDemo = "partial" })
    await btn("Récupération").click()
    await savedKey.nth(1).waitFor()
    await savedKey.first().getByRole("checkbox").click()
    await savedKey.last().getByRole("checkbox").click()
    await btn("Restaurer").click()
    await p.getByText("Restauration · 1 sur 2", { exact: true }).waitFor()
    await savedKey.nth(1).waitFor({ state: "detached" })
    assert(await savedKey.getByRole("checkbox").isChecked())
    assert.equal(await p.getByText("Éléments non déplacés", { exact: true }).count(), 0)
    await btn("Restaurer").click()
    await p.getByText("Aucun élément à restaurer", { exact: true }).waitFor()
    // Selection in a resumed scan uses the original receipt with no manual path.
    await startSingle("success")
    await p.evaluate(() => { window.selectionDemo = true })
    await option("Plus tard").click()
    await resumeDeep()
    await removed.waitFor()
    const rows = p.locator(".findingResults .file.selectable")
    assert.equal(await rows.count(), 3)
    await rows.first().locator("b").click()
    await rows.last().locator("b").click({ modifiers: ["Shift"] })
    assert.equal(await p.locator(".findingResults .file.checked").count(), 1)
    await rows.filter({ hasText: "HKCU" }).getByRole("checkbox").click()
    assert.equal(await p.locator(".findingResults .file.checked").count(), 2)
    assert.equal(await p.locator(".findingResults .protected [role=checkbox]").count(), 0)
    await check()
    await snap("choisir-residus")
    await btn("Supprimer la sélection").click()
    await p.waitForFunction(() => window.calls.some(c => c.cmd === "change_files"))
    const selectedOnly = await p.evaluate(() => window.calls.filter(c => c.cmd === "change_files").map(c => c.opt))
    assert.deepEqual(selectedOnly, [{ ids: ["local", "key"], restore: false, purge: false, selection: true }])
    await startSingle("decline")
    await p.waitForFunction(() => window.calls.some(c => c.cmd === "uninstall"))
    await btn("Fermer les détails").waitFor()
    assert.equal(await p.getByRole("dialog").count(), 0)
    assert.deepEqual(await scanCalls(), [])
    await startSingle("missing-receipt")
    await result.getByText(/Analyse indisponible/).waitFor()
    assert.equal(await result.getByRole("button", { name: /Résidus/ }).count(), 0)
    assert.deepEqual(await scanCalls(), [])
    // A scan started from the mode picker keeps errors on the results screen with an explicit retry.
    const setAfter = (after) =>
      p.evaluate((value) => {
        const prefs = JSON.parse(localStorage.getItem("prefs"))
        localStorage.setItem("prefs", JSON.stringify({ ...prefs, after: value }))
      }, after)
    await setAfter("auto")
    const scanAlert = direct.getByRole("alert")
    const retry = direct.getByRole("button", { name: "Réessayer", exact: true })
    await startSingle("inventory-error")
    await complete.waitFor()
    // The picker retries the inventory once when the first refresh failed.
    await p.evaluate(() => { window.failInventory = true })
    await option("Scanner").click()
    await scanAlert.filter({ hasText: /Inventaire indisponible/ }).waitFor()
    assert.equal(await p.getByRole("dialog").count(), 0)
    assert.deepEqual(await scanCalls(), [])
    await retry.click()
    await direct.getByText("Aucun résidu trouvé").waitFor()
    assert.deepEqual(
      (await scanCalls()).map((c) => c.receipt),
      ["receipt-app1"],
    )
    await startSingle("replacement")
    await option("Scanner").click()
    await scanAlert.filter({ hasText: /installation a changé/ }).waitFor()
    await retry.click()
    await scanAlert.filter({ hasText: /installation a changé/ }).waitFor()
    assert.deepEqual(await scanCalls(), [])
    await finish.click()
    await btn("Détails de Nouvelle application").click()
    await btn("Rechercher les résidus").click()
    await mode.waitFor()
    assert.equal((await scanCalls()).length, 1)
    assert(!("receipt" in (await scanCalls())[0]))
    await btn("Applications").click()
    await p.evaluate(() => {
      window.apps[1].name = "Nouvelle entrée"
    })
    await p.keyboard.press("F5")
    await btn("Détails de Nouvelle entrée").waitFor()
    await btn("Résidus").click()
    await appName.waitFor()
    await btn("Outils").click()
    await filesAndCaches.click()
    await btn("Analyser").waitFor()
    assert.equal(await btn("Réanalyser · F5").count(), 0)

    await startSingle("success", true)
    await p.waitForFunction(() => !!window.releaseRefresh)
    assert.deepEqual(await scanCalls(), [])
    await p.evaluate(() => window.releaseRefresh())
    await complete.waitFor()
    assert.deepEqual(await scanCalls(), [])
    await option("Scanner").click()
    await scanAlert.filter({ hasText: /Analyse interrompue/ }).waitFor()
    assert.equal(await btn("Scanner en mode avancé").count(), 0)
    assert.equal(await p.getByRole("dialog").count(), 0)
    assert.equal((await scanCalls()).length, 1)
    await retry.click()
    await direct.getByText("Aucun résidu trouvé").waitFor()
    assert.equal(await scanAlert.count(), 0)
    await removed.waitFor()
    await btn("Réanalyser · F5").waitFor()
    await btn("Scanner en mode avancé").waitFor()
    await finish.waitFor()
    assert.deepEqual(
      (await scanCalls()).map((c) => c.receipt),
      ["receipt-app1", "receipt-app1"],
    )
    await suggest.click()
    await direct.locator(".directLocked[open]").waitFor()
    assert.equal(await suggest.innerText(), "Terminer")
    assert.equal(await btn("Scanner en mode avancé").count(), 0)
    assert.deepEqual((await scanCalls()).map(c => c.mode), ["standard", "standard", "deep"])

    // Two successes, one native refusal, one unstarted program. Each retry retains its receipt.
    await resetApps()
    await p.evaluate(() => {
      window.simulate = "batch"
    })
    for (const name of ["Atlas Studio", "Boreal Notes", "Cadence Audio", "Cobalt Agenda"])
      await selectApp(name).click()
    await btn("Désinstaller").click()
    await btn("Continuer").click()
    await result.getByText(/Cadence Audio .+ annulée/).waitFor()
    await result.getByText("Une désinstallation non lancée.").waitFor()
    assert.deepEqual(
      await p.evaluate(() =>
        window.calls.filter((c) => c.cmd === "uninstall").map((c) => c.opt.id),
      ),
      ["app0", "app1", "app2"],
    )
    assert.equal(await result.getByRole("button", { name: /Résidus/ }).count(), 2)
    assert.deepEqual(await scanCalls(), [])
    await p.evaluate(() => {
      window.failNextScan = true
    })
    await btn("Résidus · Boreal Notes").click()
    await result
      .getByRole("alert")
      .filter({ hasText: /Analyse interrompue/ })
      .waitFor()
    await btn("Résidus · Atlas Studio").click()
    await removed.waitFor()
    await p.getByRole("checkbox").last().click()
    assert(await btn("Supprimer la sélection").isEnabled())
    await p.evaluate(() => {
      window.failNextScan = true
    })
    await p.keyboard.press("F5")
    await p.getByText("Analyse interrompue.", { exact: true }).waitFor()
    assert.equal(await btn("Supprimer la sélection").count(), 0)
    await p.keyboard.press("F5")
    await btn("Supprimer la sélection").waitFor()
    assert(await btn("Supprimer la sélection").isDisabled())
    await btn("Retour").click()
    await result.waitFor()
    await btn("Résidus · Boreal Notes").click()
    await removed.waitFor()
    assert.deepEqual(
      (await scanCalls()).map((c) => [c.id, c.receipt]),
      [
        ["app1", "receipt-app1"],
        ["app0", "receipt-app0"],
        ["app0", "receipt-app0"],
        ["app0", "receipt-app0"],
        ["app1", "receipt-app1"],
      ],
    )
    assert(!(await p.evaluate(() => window.calls.some((c) => c.cmd === "change_files"))))
    await setAfter("prompt")

    // Keep these registrations out of all the general inventory and removal fixtures.
    await p.setViewportSize({ width: 1216, height: 780 })
    await resetApps()
    async function addNoteFixtures(entries) {
      await p.evaluate((fixtures) => {
        for (const [name, publisher] of fixtures) {
          const location = "C:\\Program Files\\" + name
          window.apps.push({
            ...window.apps[1],
            id: "qa-" + name,
            name,
            publisher,
            version: "",
            location,
            key: "HKLM\\Software\\Demo\\" + name,
            uninstall: location + "\\uninstall.exe",
          })
        }
      }, entries)
      await p.keyboard.press("F5")
    }
    const riotApps = ["Riot Vanguard", "VALORANT", "League of Legends"]
    await addNoteFixtures([
      ["Vanguard", ""],
      ...riotApps.map((name) => [name, "Riot Games, Inc."]),
    ])
    const confirmation = p.getByRole("dialog", { name: /Désinstaller/ })
    const note = confirmation.getByRole("note")
    const guide = confirmation.getByRole("button", { name: "Guide Riot", exact: true })
    const externalActions = () =>
      p.evaluate(() => window.calls.filter((c) => ["tool", "uninstall"].includes(c.cmd)))
    for (const name of ["Vanguard", ...riotApps]) {
      await btn("Détails de " + name).click()
      if (name === "Vanguard") await openOptions(name)
      else await btn("Désinstaller").click()
      await confirmation.waitFor()
      const expected = name === "Vanguard" ? 0 : 1
      assert.equal(await note.count(), expected, name)
      assert.equal(await guide.count(), expected, name)
      if (name === "Riot Vanguard") {
        assert.match(await note.innerText(), /VALORANT et League of Legends/)
        await snap("vanguard")
      }
      await btn("Annuler").click()
      await btn("Fermer les détails").click()
      assert.deepEqual(await externalActions(), [])
    }
    await p.setViewportSize({ width: 930, height: 620 })
    for (const name of riotApps) await selectApp(name).click()
    await btn("Désinstaller").click()
    await confirmation.waitFor()
    for (const name of riotApps)
      await confirmation.locator(".dialogList").getByText(name, { exact: true }).waitFor()
    assert.equal(await note.count(), 1)
    assert.equal(await guide.count(), 1)
    assert.doesNotMatch(await note.innerText(), /VALORANT|League of Legends/)
    assert(await confirmation.evaluate((el) => el.scrollHeight <= el.clientHeight + 1))
    await snap("vanguard-lot")
    assert.deepEqual(await externalActions(), [])
    await guide.click()
    await btn("Annuler").click()
    assert.deepEqual(await externalActions(), [{ cmd: "tool", opt: { id: "riot-vanguard" } }])

    // Isolate the vendor-specific inventory. No native tool actually runs in this preview.
    await resetApps()
    const guideCases = [
      ["Riot Vanguard", "Riot Games, Inc.", "Guide Riot", "riot-vanguard"],
      ["Adobe Creative Cloud", "Adobe Inc.", "Guide Adobe", "adobe-creative-cloud"],
      ["McAfee LiveSafe", "McAfee, LLC", "Guide McAfee", "mcafee-uninstall"],
      ["Norton 360", "Gen Digital Inc.", "Guide Norton", "norton-uninstall"],
      ["Autodesk AutoCAD 2025", "Autodesk, Inc.", "Guide Autodesk", "autodesk-uninstall"],
    ]
    const otherAutodesk = "Autodesk Revit 2025"
    const wrongPublisher = "Norton 360 Deluxe"
    await addNoteFixtures([
      ...guideCases,
      [otherAutodesk, "Autodesk"],
      [wrongPublisher, "Éditeur tiers"],
    ])
    for (const [name, , label] of [[wrongPublisher], ...guideCases.slice(1)]) {
      await btn("Détails de " + name).click()
      if (label) await btn("Désinstaller").click()
      else await openOptions(name)
      await confirmation.waitFor()
      assert.equal(await note.count(), label ? 1 : 0, name)
      if (label) await note.getByRole("button", { name: label, exact: true }).waitFor()
      await btn("Annuler").click()
      await btn("Fermer les détails").click()
    }
    for (const [name] of guideCases) await selectApp(name).click()
    await selectApp(otherAutodesk).click()
    await btn("Désinstaller").click()
    await confirmation.waitFor()
    assert.equal(await note.count(), guideCases.length)
    assert(
      await confirmation.evaluate(
        (el) => el.scrollHeight <= el.clientHeight + 1 && el.scrollWidth <= el.clientWidth + 1,
      ),
    )
    await snap("guides-lot")
    assert.deepEqual(await externalActions(), [])
    for (const [, , label] of guideCases)
      await note.getByRole("button", { name: label, exact: true }).click()
    await btn("Annuler").click()
    assert.deepEqual(
      await externalActions(),
      guideCases.map(([, , , id]) => ({ cmd: "tool", opt: { id } })),
    )
    await resetApps()
    await btn("Outils").click()
    await btn("Suivre une installation").click()
    await p.getByRole("heading", { name: "Repérer les changements d’une installation" }).waitFor()
    await p
      .getByText(
        "Démarrez le suivi avant l’installation pour comparer ensuite les fichiers et le registre.",
        { exact: true },
      )
      .waitFor()
    await snap("suivi")
    await btn("Démarrer le suivi").click()
    await btn("Comparer").waitFor()
    await btn("Applications").click()
    await p.getByRole("button", { name: /Suivi en cours/ }).click()
    await p.getByRole("heading", { name: "Installez l’application" }).waitFor()
    await p
      .getByText("Gardez Plume ouvert et cliquez sur « Comparer » à la fin de l’installation.", {
        exact: true,
      })
      .waitFor()
    assert.equal(await p.locator(".watchStart small").count(), 0)
    await snap("suivi-actif")
    await btn("Annuler le suivi").click()
    await btn("Démarrer le suivi").click()
    await p.evaluate(() => {
      window.failWatch = true
    })
    await btn("Comparer").click()
    await p.getByText("Mesure indisponible.").waitFor()
    await btn("Comparer").click()
    await p.getByText("boreal.exe", { exact: true }).waitFor()
    await check()
    await snap("suivi-compact")
    await btn("Modifications").click()
    await p.getByText("1 sur 7", { exact: true }).waitFor()
    await btn("Exporter la liste").click()
    await btn("Tableur (.csv)").click()
    const watchExport = await p.evaluate(
      () => window.calls.find((c) => c.cmd === "export_list" && c.opt.source === "watch").opt,
    )
    assert.deepEqual(watchExport.ids, ["measurement-1:5"])
    await btn("Retraits").click()
    await p.getByText("Boreal Starter.lnk", { exact: true }).waitFor()
    await btn("Ajouts").click()
    await p.getByLabel("Filtrer les changements").fill("boreal.exe")
    assert.equal(await btn("Copier le chemin").count(), 1)
    await btn("Nouveau suivi").click()
    await btn("Annuler le suivi").click()
    await p.setViewportSize({ width: 1216, height: 780 })
    await p.getByText("7 sur 7", { exact: true }).waitFor()
    await snap("suivi-rapport")
    assert.equal(
      await btn("Vérifier les ajouts").getAttribute("title"),
      "Vérifier quels chemins existent encore après la désinstallation.",
    )
    await btn("Vérifier les ajouts").click()
    await p.getByText("Invérifiable", { exact: true }).waitFor()
    assert.equal(await p.getByText("Absent", { exact: true }).count(), 3)
    await p.setViewportSize({ width: 930, height: 620 })
    await check()
    await snap("suivi-verification")
    await btn("Encore présents").click()
    await p.getByText("1 sur 7", { exact: true }).waitFor()
    assert.equal(await btn("Copier le chemin").count(), 1)
    await btn("Exporter la liste").click()
    await btn("Tableur (.csv)").click()
    assert.deepEqual(
      await p.evaluate(
        () =>
          window.calls.filter((c) => c.cmd === "export_list" && c.opt.source === "watch").at(-1)
            .opt.ids,
      ),
      ["measurement-2:4"],
    )
    await btn("Revérifier").click()
    await btn("Tout").click()
    await p.getByText("7 sur 7", { exact: true }).waitFor()
    assert.equal(await btn("Mettre en quarantaine").count(), 0)
    await resetApps()
    await p.evaluate(() => {
      window.systemTest = true
    })
    await btn("Détails de Atlas Studio").click()
    await btn("Options de recherche").click()
    await btn("Avancé").click()
    await btn("Système").waitFor()
    await p.getByText("Plume n’a pas pu vérifier toutes les tâches planifiées.", { exact: true }).waitFor()
    await p.setViewportSize({ width: 930, height: 620 })
    await check()
    await snap("references-systeme")
    await btn("Système").click()
    for (const name of ["Services Windows", "Pilotes Windows", "Planificateur de tâches"])
      await p.getByText(name, { exact: true }).waitFor()
    assert.equal(await p.getByRole("checkbox").count(), 0)
    assert.equal(await btn("Afficher dans l’Explorateur").count(), 0)
    assert.equal(await btn("Sauvegarder la clé en .reg").count(), 0)
    assert(await btn("Supprimer la sélection").isDisabled())
    await btn("Déplaçables").click()
    assert.equal(await p.getByText("Services Windows", { exact: true }).count(), 0)
    assert.deepEqual(errors, [])
    await englishPreview({ p, btn, check, snap })
    assert.deepEqual(errors, [])
    await updatesPreview({ p, btn, check, snap })
    assert.deepEqual(errors, [])
    await tutorialPreview({ p, btn, check, snap })
    await require("./residue.cjs")({ p, btn, check, snap })
    await require("./unconfirmed.cjs")({ p, btn, check, snap })
    await require("./battle-net.cjs")({ p, btn, check, snap })
    await require("./vendor-guides.cjs")({ p, btn, check, snap })
    await require("./app-icons.cjs")({ p, btn, check, snap })
    assert.deepEqual(errors, [])
    console.log("Scale " + scale + ", axe-core, " + checked + " audits", JSON.stringify(issues))
    console.log(
      "OK · Refresh identity, replacement protection, receipt-bound retries, missing receipt and inventory failure, interrupted batch review, no stale selections or results.",
    )
    assert.equal(issues.length, 0)
    console.log(
      "OK · Uninstall, rescan, Store, vendor notes, exports, exclusions, batch, keyboard, cancellation, checkpoint, quarantine, shortcuts, system references and installation tracking. 2 themes, 2 sizes, 8 pages. No JavaScript errors.",
    )
  } finally {
    await b.close()
  }
})().catch((e) => {
  console.error(e)
  process.exitCode = 1
})
