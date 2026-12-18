const assert = require("node:assert/strict")
const { version } = require("../package.json")

const tour = (p, en = false) =>
  p.getByRole("dialog", { name: en ? "Tutorial" : "Tutoriel", exact: true })
// Viewport changes can cause additional, asynchronous icon batches.
const commands = (p) =>
  p.evaluate(() => window.calls.map(({ cmd }) => cmd).filter((cmd) => cmd !== "app_icons"))
const ready = (p) =>
  p.waitForFunction(
    () => !!document.querySelector(".entry .logo img"),
  )

// Keep the original application journey on its default, French profile.
exports.skipFirstTutorial = async (p) => {
  const dialog = tour(p)
  await dialog.waitFor()
  await ready(p)
  const before = await commands(p)
  await dialog.getByRole("button", { name: "Passer", exact: true }).click()
  await dialog.waitFor({ state: "hidden" })
  assert.deepEqual(await commands(p), before)
  await p.reload()
  await ready(p)
  assert.equal(await dialog.count(), 0)
  assert.deepEqual((await commands(p)).sort(), before.sort())
}

exports.tutorialPreview = async ({ p, btn, check, snap }) => {
  // Only reset storage on the isolated plume.test origin, after the other journeys.
  const profile = async (values = {}, diagnostic = false) => {
    await p.evaluate((data) => {
      if (location.origin !== "http://plume.test") throw new Error("Unexpected QA origin")
      localStorage.removeItem("prefs")
      localStorage.removeItem("plume.version")
      for (const [key, value] of Object.entries(data)) localStorage.setItem(key, value)
    }, values)
    await p.goto("http://plume.test/" + (diagnostic ? "?diagnostic=1" : ""))
    await ready(p)
  }
  await profile({}, true)
  await p.waitForFunction(() => window.calls.some((c) => c.cmd === "rendered"))
  assert.equal(await p.getByRole("dialog").count(), 0)
  assert.deepEqual(
    await p.evaluate(() => [
      localStorage.getItem("prefs"),
      localStorage.getItem("plume.version"),
    ]),
    [null, null],
  )
  await profile({ "plume.version": version })
  await btn("Réglages").waitFor()
  assert.equal(await p.getByRole("dialog").count(), 0)

  const headings = []
  for (const en of [false, true]) {
    await p.setViewportSize(en ? { width: 1216, height: 780 } : { width: 930, height: 620 })
    await p.emulateMedia({ reducedMotion: en ? "reduce" : "no-preference" })
    const dialog = tour(p, en)
    const title = dialog.locator("h2:visible")
    const scene = dialog.locator(".tourScene")
    const skip = btn(en ? "Skip" : "Passer")
    const back = btn(en ? "Back" : "Précédent")
    const next = btn(en ? "Next" : "Suivant")
    const finish = btn(en ? "Finish" : "Terminer")
    const settings = en ? "Settings" : "Réglages"
    const replay = btn(en ? "Tutorial" : "Tutoriel")
    const move = async (action) => {
      const old = await title.innerText()
      await action()
      await dialog
        .getByRole("heading", { name: old, exact: true })
        .waitFor({ state: "hidden" })
      await title.waitFor()
    }

    // A profile containing only prefs must also be treated as an existing profile.
    await profile(en ? { prefs: JSON.stringify({ language: "en", theme: "light" }) } : {})
    if (en) {
      await btn(settings).click()
      assert.equal(await dialog.count(), 0)
    } else await dialog.waitFor()
    await p.locator(en ? "#shell.light" : "#shell.dark").waitFor()
    const before = await commands(p)
    if (en) await replay.click()
    const titles = []
    let animatedSteps = 0
    for (let step = 1; step <= 4; step++) {
      await skip.waitFor()
      assert(await skip.isEnabled())
      assert.equal(await scene.getAttribute("aria-hidden"), "true")
      const heading = (await title.innerText()).trim()
      assert(heading && !titles.includes(heading))
      titles.push(heading)
      if (en) assert.notEqual(heading, headings[step - 1])
      else headings.push(heading)
      if (step === 1) assert(!(await back.count()) || (await back.isDisabled()))
      else assert(await back.isEnabled())
      await (step === 4 ? finish : next).waitFor()
      await check()
      const animated = await scene.evaluate((el) =>
        el
          .getAnimations({ subtree: true })
          .some(
            (a) =>
              a.playState === "running" && a.effect.getComputedTiming().activeDuration > 1,
          ),
      )
      if (animated) animatedSteps++
      await snap((en ? "en-" : "") + "tutorial-" + step)
      if (step === 1) {
        const replayMotion = dialog.getByTitle(en ? "Replay animation" : "Rejouer l’animation")
        assert.equal(await replayMotion.isVisible(), !en)
        if (!en) {
          const firstScene = await scene.elementHandle()
          await replayMotion.click()
          assert.equal(await firstScene.evaluate((el) => el.isConnected), false)
          assert.equal(await title.innerText(), heading)
        }
        await move(() => p.keyboard.press("ArrowRight"))
        const second = await title.innerText()
        await move(() => p.keyboard.press("ArrowLeft"))
        assert.equal(await title.innerText(), heading)
        await move(() => next.click())
        assert.equal(await title.innerText(), second)
        await move(() => back.click())
        assert.equal(await title.innerText(), heading)
      }
      if (step < 4) await move(() => next.click())
    }
    if (en) assert.equal(animatedSteps, 0, "Reduced motion must stop tutorial animations")
    else assert.equal(animatedSteps, 4, "Expected motion on every step")
    await finish.click()
    await dialog.waitFor({ state: "hidden" })
    assert.deepEqual(await commands(p), before)
    await p.reload()
    await ready(p)
    await btn(settings).waitFor()
    assert.equal(await dialog.count(), 0)

    for (const page of [settings, en ? "Recovery" : "Récupération"]) {
      await btn(page).click()
      await replay.waitFor()
      const baseline = await commands(p)
      await replay.click()
      await dialog.waitFor()
      await skip.waitFor()
      await p.keyboard.press("Escape")
      await dialog.waitFor({ state: "hidden" })
      assert.deepEqual(await commands(p), baseline)
    }
  }
  await p.emulateMedia({ reducedMotion: "no-preference" })
}
