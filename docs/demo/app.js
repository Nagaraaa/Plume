// Browser-only simulation. All app names, paths and measurements are fixtures.
// Nothing is read from the machine or saved between page loads.
const samples = [
  ["Boreal Notes", "Boreal", "1.1.0", 65, 52, "notes"],
  ["Atlas Studio", "Atlas Labs", "2.0.0", 326, 249, "atlas"],
  ["Cadence Audio", "Studio Cadence", "3.2.0", 1120, 1002, "audio"],
  ["Cobalt Agenda", "Cobalt Labs", "1.3.0", 13, 19, "agenda"],
  ["Dune Browser", "Dune Software", "12.4.0", 342, 335, "browser"],
  ["Ember Editor", "Ember Tools", "4.5.0", 112, 82, "editor"],
].map(([name, publisher, version, reported, disk, icon]) => ({
  name,
  publisher,
  version,
  reported,
  disk,
  icon,
}))

const icons = {
  star: "m12 2 3.1 6.4 7 1-5.1 5 1.2 7-6.2-3.3-6.2 3.3 1.2-7-5.1-5 7-1Z",
  download: "M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5",
  globe: "M2 12a10 10 0 1 1 20 0 10 10 0 1 1-20 0m0 0h20M12 2q-9 10 0 20 9-10 0-20Z",
  apps: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  vault: "M3 4h18v5H3zM5 9v11h14V9M10 13h4",
  history: "M3 11a9 9 0 1 1 1 6M3 5v6h6M12 7v5l3 2",
  reset: "M4 5v6h6M4 11a8 8 0 1 1 1 5",
  back: "M20 12H4m7-7-7 7 7 7",
  next: "m9 6 6 6-6 6",
  drive: "M2 14h20v6H2zM2 14l4-10h12l4 10M6 17h1m3 0h1",
  trash: "M3 6h18M9 6V3h6v3m-10 0 1 15h12l1-15M10 10v7m4-7v7",
  folder: "M3 6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v10H3z",
  lock: "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3m-4 5v2",
  check: "m4 12 5 5 11-11",
  restore: "M3 10h12a6 6 0 0 1 0 12h-2M9 4l-6 6 6 6",
  notes: "M6 3h12v18H6zM9 8h6M9 12h6M9 16h3",
  atlas: "m2 19 10-16 10 16h-5l-5-8-5 8z",
  audio: "M3 10v5m4-9v12m5-15v18m5-15v12m4-9v5",
  agenda: "M3 6h18v15H3ZM7 3v6m10-6v6M4 11h16m-6 4h2",
  browser: "M12 2A10 10 0 1 1 2 12Q8 14 12 2Zm1 7q-8 7-2 9a5 5 0 0 0 6-5Z",
  editor: "m4 16 12-12 4 4L8 20H4zM13 7l4 4m-4 9h7",
}
function symbol(key) {
  return `<svg aria-hidden="true" viewBox="0 0 24 24"><path d="${icons[key]}"/></svg>`
}
function badge(app) {
  return `<span class="badge ${app.icon}">${symbol(app.icon)}</span>`
}

const get = (id) => document.getElementById(id)
const pick = new URLSearchParams(location.search).get("lang")
let fr = pick === "fr" || (pick !== "en" && navigator.language.startsWith("fr"))
const t = (en, french) => (fr ? french : en)
const size = (n) =>
  new Intl.NumberFormat(t("en", "fr"), { maximumFractionDigits: 1 }).format(
    n >= 1024 ? n / 1024 : n,
  ) +
  " " +
  (n >= 1024 ? t("GB", "Go") : t("MB", "Mo"))
const folder = (app) => "C:\\Program Files\\" + app.name
const appData = "C:\\Users\\Demo\\AppData\\"
function results(app) {
  return [
    {
      path: appData + "Local\\" + app.name,
      label: t("Local data", "Données locales"),
      mb: Math.round(app.disk * 0.18 * 10) / 10,
    },
    { path: appData + "Roaming\\" + app.name, label: t("Settings", "Réglages"), mb: 1.2 },
    {
      path: "HKCU\\Software\\" + app.name,
      label: t("Registry · read-only", "Registre · lecture seule"),
      locked: true,
    },
  ]
}

function fresh() {
  return {
    active: samples[0],
    measured: new Set(),
    removed: new Set(),
    vault: new Map(),
    log: [],
    page: "apps",
  }
}
let state = fresh()
const installed = () => samples.filter((app) => !state.removed.has(app))
const key = (app, index) => app.icon + "-" + index
const tabs = () => ({
  apps: t("Apps", "Applications"),
  vault: t("Quarantine", "Quarantaine"),
  history: t("History", "Historique"),
})
function language() {
  document.documentElement.lang = t("en", "fr")
  document.title = t(
    "Plume — Windows uninstaller · Interactive demo",
    "Plume — Désinstalleur Windows · Démo interactive",
  )
  document.querySelector("h1").textContent = t(
    "What’s left after an uninstall?",
    "Que reste-t-il après une désinstallation ?",
  )
  document.querySelector(".intro").textContent = t(
    "Try removing a sample app. Nothing changes on your PC.",
    "Désinstalle une application fictive sans rien changer sur ton PC.",
  )
  get("language").innerHTML = symbol("globe") + t("FR", "EN")
  get("language").setAttribute("aria-label", t("FR · Français", "EN · English"))
  get("language").lang = t("fr", "en")
  get("github").innerHTML = symbol("star") + `<span>${t("Star on ", "Étoile sur ")}</span>GitHub`
  get("download").innerHTML = symbol("download") + t("Download", "Télécharger")
  document.querySelector("footer").innerHTML =
    `Windows x64 <b>·</b> ${t("Unsigned preview", "Préversion non signée")} 0.12.6 <b>·</b> <a href="https://github.com/Nagaraaa/Plume/blob/main/LICENSE">MIT</a>`
}
function inventory() {
  const apps = installed()
  if (!apps.length)
    return empty(
      "apps",
      t("All sample apps removed", "Toutes les applications fictives ont été retirées"),
      "reset",
      t("Restart demo", "Recommencer"),
    )
  const current = state.active
  const isMeasured = state.measured.has(current)
  const title = "Application"
  const installedDate = new Intl.DateTimeFormat(t("en-US", "fr-FR"), {
    dateStyle: "medium",
  }).format(new Date(2026, 9 - samples.indexOf(current), 12))
  return `<div class="inventory">
  <div class="list">
   <div class="head"><span>${title}</span><span>${t("Size", "Taille")}</span></div>
   ${apps
     .map(
       (app) => `<button data-id="select-${app.icon}" aria-pressed="${current === app}">
      ${badge(app)}<span class="identity"><strong>${app.name}</strong><small>${app.publisher}</small></span>
      <span class="size">${size(app.reported)}</span>${symbol("next")}
    </button>`,
     )
     .join("")}
  </div>
  <div class="inspector">
    <select aria-label="${title}" id="selector">${apps.map((app) => `<option value="${app.icon}" ${app === current ? "selected" : ""}>${app.name}</option>`).join("")}</select>
    <div class="profile">${badge(current)}<span class="identity"><strong>${current.name}</strong><small>${current.publisher}</small></span><span class="type">EXE</span></div>
    <dl><div><dt>Version</dt><dd>${current.version}</dd></div>
    <div><dt>${t("Installed", "Installation")}</dt><dd>${installedDate}</dd></div>
    <div><dt>${t("Reported size", "Taille déclarée")}</dt><dd>${size(current.reported)}</dd></div>
    <div><dt>${t("On disk", "Sur le disque")}</dt><dd data-id="metric" tabindex="-1">${isMeasured ? size(current.disk) : `<button class="link" data-id="measure">${symbol("drive")}${t("Measure", "Mesurer")}</button>`}</dd></div></dl>
    <div class="location"><small>${t("Location", "Emplacement")}</small>${symbol("folder")}${folder(current)}</div>
    <button class="primary" data-id="remove">${symbol("trash")}${t("Simulate uninstall", "Simuler la désinstallation")}</button>
  </div>
 </div>`
}
function empty(icon, title, id, label) {
  return `<div class="empty">${symbol(icon)}<h2>${title}</h2><button class="secondary" data-id="${id}">${label}</button></div>`
}
function review() {
  const app = state.active
  return `<div class="review">
  <div class="profile">${badge(app)}<div><h2>${app.name}</h2><span class="note">${symbol("check")}${t("Removed from the app list", "Retirée de la liste des applications")}</span></div></div>
  <p>${t("Select what to move to quarantine. Leave settings unchecked to keep them.", "Coche les éléments à déplacer en quarantaine. Laisse les réglages décochés pour les garder.")}</p>
  ${results(app)
    .map((item, i) => {
      const held = state.vault.has(key(app, i))
      return `<label class="item ${item.locked || held ? "fixed" : ""}">
      ${item.locked ? symbol("lock") : held ? symbol("vault") : `<input type="checkbox" value="${i}">`}
      <span class="identity"><strong>${item.path}</strong><small>${held ? t("In quarantine", "En quarantaine") : item.label}</small></span>
      <span>${item.mb ? size(item.mb) : ""}</span>
    </label>`
    })
    .join("")}
  <div class="actions"><button data-id="apps">${symbol("back")}${tabs().apps}</button>
  <button class="primary" disabled data-id="move">${symbol("vault")}${t("Move to quarantine", "Mettre en quarantaine")}</button></div>
  </div>`
}
function quarantine() {
  if (!state.vault.size)
    return empty(
      "vault",
      t("Quarantine is empty", "La quarantaine est vide"),
      "apps",
      t("View apps", "Voir les applications"),
    )
  return (
    `<div class="journal"><h2>${tabs().vault}</h2><p>${t("Restoring a folder does not reinstall the app.", "Restaurer un dossier ne réinstalle pas l’application.")}</p>` +
    [...state.vault]
      .map(
        ([id, { app, index }]) => `<div class="item">
 ${badge(app)}<span class="identity"><strong>${app.name} · ${results(app)[index].label}</strong><small>${results(app)[index].path}</small></span>
 <button class="secondary" data-id="restore-${id}" aria-label="${t("Restore", "Restaurer")} · ${app.name} · ${results(app)[index].label}">${symbol("restore")}${t("Restore", "Restaurer")}</button>
 </div>`,
      )
      .join("") +
    "</div>"
  )
}
function historyView() {
  if (!state.log.length)
    return empty(
      "history",
      t("No actions yet", "Aucune action pour le moment"),
      "apps",
      t("View apps", "Voir les applications"),
    )
  const labels = {
    remove: t("Uninstall simulated", "Désinstallation simulée"),
    move: t("Moved to quarantine", "Déplacement en quarantaine"),
    restore: t("Folder restored", "Dossier restauré"),
  }
  return (
    `<div class="journal"><h2>${tabs().history}</h2>` +
    state.log
      .map(
        ({
          app,
          action,
          index,
        }) => `<div class="item">${badge(app)}<span class="identity"><strong>${app.name}</strong><small>${labels[action]}${index != null ? " · " + results(app)[index].label : ""}</small></span>
 ${action === "remove" ? `<button class="secondary" data-id="review-${app.icon}">${t("Review", "Examiner")}${symbol("next")}</button>` : ""}</div>`,
      )
      .join("") +
    "</div>"
  )
}
const checked = () =>
  [...document.querySelectorAll(".review input:checked")].map((box) => Number(box.value))
function render(page, focus, notice = "") {
  state.page = page
  const current = page === "review" ? "apps" : page
  get("bar").innerHTML =
    Object.entries(tabs())
      .map(
        ([id, label]) =>
          `<button data-id="${id}" aria-pressed="${id === current}">${symbol(id)}${label}${id === "vault" && state.vault.size ? `<span class="count">${state.vault.size}</span>` : ""}</button>`,
      )
      .join("") +
    `<button data-id="reset" title="${t("Reset demo", "Réinitialiser la démo")}" aria-label="${t("Reset demo", "Réinitialiser la démo")}">${symbol("reset")}<span>${t("Reset", "Réinitialiser")}</span></button>`
  const panel = get("panel")
  panel.innerHTML = { apps: inventory, review, vault: quarantine, history: historyView }[page]()
  panel.scrollTop = 0
  if (focus) {
    const target =
      document.querySelector('[data-id="' + focus + '"]') ||
      panel.querySelector("h2") ||
      get("selector")
    if (target) {
      if (target.tagName === "H2") target.tabIndex = -1
      target.focus({ preventScroll: true })
    }
  }
  get("status").textContent = notice
}
function show(app, focus) {
  state.active = app
  render("apps", focus)
}
get("language").onclick = () => {
  const selected = checked()
  fr = !fr
  history.replaceState(null, "", "?lang=" + t("en", "fr"))
  language()
  render(state.page)
  for (const i of selected)
    document.querySelector('.review input[value="' + i + '"]').checked = true
  if (selected.length) document.querySelector('[data-id="move"]').disabled = false
}
get("window").onchange = (event) => {
  if (event.target.id === "selector")
    show(
      samples.find((app) => app.icon === event.target.value),
      "selector",
    )
  else if (event.target.type === "checkbox")
    document.querySelector('[data-id="move"]').disabled = !checked().length
}
get("window").onclick = (event) => {
  const id = event.target.closest("[data-id]")?.dataset.id
  if (!id) return
  const app = state.active
  if (id === "reset") {
    state = fresh()
    render("apps", id, t("Demo reset", "Démo réinitialisée"))
  } else if (id === "apps") {
    show(installed().includes(app) ? app : installed()[0], id)
  } else if (id === "vault" || id === "history") {
    render(id, id)
  } else if (id.startsWith("select-")) {
    show(
      samples.find((a) => a.icon === id.slice(7)),
      id,
    )
  } else if (id === "measure") {
    state.measured.add(app)
    render("apps", "metric", t("Folder size", "Taille du dossier") + " · " + size(app.disk))
  } else if (id === "remove") {
    state.removed.add(app)
    state.log.unshift({ app, action: id })
    render("review", "heading")
  } else if (id.startsWith("review-")) {
    state.active = samples.find((a) => a.icon === id.slice(7))
    render("review", "heading")
  } else if (id === "move") {
    for (const index of checked()) {
      state.vault.set(key(app, index), { app, index })
      state.log.unshift({ app, index, action: id })
    }
    render("vault", "heading", t("Moved to quarantine", "Déplacement en quarantaine"))
  } else if (id.startsWith("restore-")) {
    const k = id.slice(8)
    const record = state.vault.get(k)
    if (!record) return
    state.log.unshift({ ...record, action: "restore" })
    state.vault.delete(k)
    render("vault", "heading", t("Folder restored", "Dossier restauré") + " · " + record.app.name)
  }
}
language()
render("apps")
