// Two people in two browser windows, with the cameras that Chromium makes up for tests.
import { chromium } from "playwright-core";
import { existsSync, readdirSync } from "node:fs";

export function findChromium() {
  if (process.env.CHROMIUM) return process.env.CHROMIUM;
  const root = "/opt/pw-browsers";
  if (!existsSync(root)) return undefined;
  return readdirSync(root)
    .filter((name) => /^chromium-\d+$/.test(name))
    .flatMap((name) => readdirSync(`${root}/${name}`).map((folder) => `${root}/${name}/${folder}/chrome`))
    .find(existsSync);
}

export async function launch(more = [], executablePath = findChromium()) {
  return chromium.launch({
    executablePath,
    channel: executablePath ? undefined : "chrome",
    args: [
      "--use-fake-device-for-media-stream",
      "--use-fake-ui-for-media-stream",
      "--autoplay-policy=no-user-gesture-required",
      ...more,
    ],
  });
}

/** Opens a page as a new person, and collects everything that goes wrong in it. */
export async function person(browser, url, { size = { width: 390, height: 844 }, touch = true, calm = false, before } = {}) {
  const context = await browser.newContext({
    viewport: size,
    hasTouch: touch,
    reducedMotion: calm ? "reduce" : "no-preference",
    permissions: ["camera", "microphone", "clipboard-read", "clipboard-write"],
  });
  const page = await context.newPage();
  page.problems = [];
  page.on("console", (line) => {
    // Computers without a graphics card talk a lot about their speed.
    if (["error", "warning"].includes(line.type()) && !line.text().includes("GL Driver Message")) page.problems.push(line.text());
  });
  page.on("pageerror", (error) => page.problems.push(String(error)));
  if (before) await page.addInitScript(before);
  await page.goto(String(url));
  return page;
}

export const stage = (page) => page.evaluate(() => document.body.dataset.stage);
export const until = (page, name, timeout = 15_000) =>
  page.waitForFunction((name) => document.body.dataset.stage === name, name, { timeout });

/** A starts a call, B opens the link. Returns when both see each other. */
export async function meet(a, open) {
  await a.click("[data-do=start]");
  if (await a.isVisible("#direct")) await a.click("[data-do=direct-ok]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  const link = await a.inputValue("#link");
  const b = await open(link);
  await b.click("[data-do=join]");
  await Promise.all([until(a, "call"), until(b, "call")]);
  return { b, link };
}
