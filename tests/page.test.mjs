// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// The pages with words: four languages, no scrolling, and QR codes that are scanned, copied and shared.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";
import { serve } from "./server.mjs";
import { flowing, holds, launch, meet, person, spy, until } from "./browser.mjs";

const LINK = "#ASjDjfvJWUHrgL-dOlnJARKElaqftLDx1A2TViwI1rKBuU4";
const TITLES = { en: "Video calls for two.", es: "Videollamadas para dos.", ja: "ふたりのビデオ通話。", zh: "两个人的视频通话。" };

let server, browser;
before(async () => {
  server = await serve({ page: true });
  browser = await launch();
});
after(async () => {
  await browser.close();
  await server.stop();
});

const open = (link, more = {}) => person(browser, link ?? server.url, { before: spy, ...more });
const close = (...pages) => Promise.all(pages.map((page) => page.context().close()));
const speak = (page, name) => page.click(`#speak-${name}`);
/** What an element says, without the invisible marks for the ends of lines in Japanese and Chinese. */
const says = async (page, what) => (await page.textContent(what)).replaceAll(/[\u200b\u2060]/g, "");

/** Everything on the page that people can read or hear, visible or not. */
const words = (page) =>
  page.evaluate(() => {
    const found = [];
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walk.nextNode()) {
      const { nodeValue, parentElement } = walk.currentNode;
      if (nodeValue.trim() && !parentElement.closest("noscript")) found.push(nodeValue.trim());
    }
    for (const element of document.querySelectorAll("[aria-label], [placeholder], [title]")) {
      for (const name of ["aria-label", "placeholder", "title"]) if (element.hasAttribute(name)) found.push(element.getAttribute(name));
    }
    return found;
  });

/** Fails if something on the page is still in English. Names are the same everywhere. */
async function speaks(page, name) {
  const all = await words(page);
  assert.ok(all.length > 200, `${all.length} texts`);
  // Two words in our letters are never Japanese or Chinese, except for these names.
  const plain = (text) => text.replace(/Android System WebView|Manuel Herrador Muñoz|Google Play/, "");
  const left = all.filter((text) => /[a-z]{2,} [a-z]{2,}/i.test(plain(text)));
  if (name === "es") {
    const english = /\b(the|your|you|they|this|with|call|link|picture|nobody)\b/i;
    assert.deepEqual(all.filter((text) => english.test(text)), []);
  } else {
    assert.deepEqual(left, []);
  }
}

test("one click changes the language of everything, and the page remembers it", async () => {
  const a = await open();
  await until(a, "home");
  assert.equal(await says(a, "h1:visible"), TITLES.en, "the browser asks for English");
  const english = await words(a);
  for (const name of ["es", "ja", "zh", "en"]) {
    await speak(a, name);
    assert.equal(await says(a, "h1:visible"), TITLES[name]);
    assert.equal(await a.getAttribute("html", "lang"), name);
    const pressed = await a.locator("[data-speak][aria-pressed=true]").evaluateAll((all) => all.map((button) => button.lang));
    assert.deepEqual(pressed, [name]);
    if (name !== "en") await speaks(a, name);
  }
  assert.deepEqual(await words(a), english, "nothing gets lost on the way");
  await a.click(".top [data-do=settings]");
  assert.equal(await a.textContent("#settings .advice a"), "ExpressTURN");
  assert.ok(await a.isVisible("#settings .advice"), "how to get a TURN server for free");
  await a.click("#settings [data-do=close]");
  await speak(a, "ja");
  assert.equal(await a.title(), "tailzap：ふたりのビデオ通話");
  await a.reload();
  await until(a, "home");
  assert.equal(await says(a, "h1:visible"), TITLES.ja);
  // An end of a call that is on the page already.
  await a.goto(`${server.url}#ASjDjfv`);
  await until(a, "over");
  assert.equal(await says(a, "#over-title"), "このリンクは不完全です。");
  await speak(a, "es");
  assert.equal(await a.textContent("#over-title"), "Este enlace no está completo.");
  assert.equal(await a.textContent("#over-first"), "Iniciar llamada");
  assert.deepEqual(a.problems, []);
  await close(a);
});

test("the first time, the page speaks the language of the browser", async () => {
  for (const [locale, name] of [["es-MX", "es"], ["ja-JP", "ja"], ["zh-TW", "zh"], ["en-GB", "en"], ["fr-FR", "en"]]) {
    const page = await open(server.url, { locale });
    await until(page, "home");
    assert.equal(await says(page, "h1:visible"), TITLES[name], locale);
    await close(page);
  }
});

test("in a call, both see their own language", async () => {
  const a = await open(server.url, { locale: "ja-JP" });
  const { b } = await meet(a, (link) => open(link, { locale: "es-ES" }));
  await flowing(a, b);
  await a.waitForFunction(() => /^鍵1、交換まで\d:\d\d$/.test(document.querySelector("#lock-note").textContent));
  await b.waitForFunction(() => /^Clave 1, nueva en \d:\d\d$/.test(document.querySelector("#lock-note").textContent));
  await b.click("[data-do=same]");
  assert.equal(await b.textContent("#lock-word"), "Cifrada y comprobada");
  await b.click("#zap");
  await b.click("#mic");
  await a.click("[data-do=same]");
  await a.waitForFunction(() => document.querySelector("#call-note").textContent === "相手はミュート中です");
  assert.match(await a.textContent("#talk"), /ZAP！相手が呼んでいます/);
  assert.match(await b.textContent("#talk"), /Le has mandado un ZAP/);
  assert.equal(await b.getAttribute("#mic", "aria-label"), "Activar el micrófono");
  await speaks(a, "ja");
  await speaks(b, "es");
  // After the call, the files are still there, and speak another language as soon as the page does.
  await b.click("[data-do=chat]");
  const [chooser] = await Promise.all([a.waitForEvent("filechooser"), a.evaluate(() => document.querySelector("#files").click())]);
  await chooser.setFiles({ name: "run.exe", mimeType: "application/octet-stream", buffer: Buffer.alloc(2_345_678, 7) });
  await b.click("#talk .file .yes");
  await b.waitForFunction(() => document.querySelector("#talk .file small").textContent === "2,3 MB. Recibido y comprobado");
  await a.click("#chat [data-do=chat]");
  await a.click("#end");
  await until(b, "over");
  assert.equal(await b.textContent("#over-title"), "Han colgado.");
  await speak(b, "zh");
  assert.equal(await b.textContent("#over-title"), "对方挂断了。");
  assert.equal(await b.textContent("#got-files small"), "2.3 MB. 已收到并核对");
  assert.equal(await b.textContent("#got-files .yes"), "保存");
  assert.match(await b.textContent("#got-files .warn"), /启动程序/);
  await speaks(b, "zh");
  await close(a, b);
});

test("nobody has to scroll on the start page, on any screen and in any language", async () => {
  const phones = [[412, 820], [390, 664], [360, 640], [844, 390]];
  for (const [width, height] of [[1841, 903], [1536, 730], [1366, 650], [1280, 585], [820, 1180], ...phones]) {
    const page = await open(server.url, { size: { width, height }, touch: width < 1000 });
    await until(page, "home");
    for (const name of Object.keys(TITLES)) {
      await speak(page, name);
      await page.evaluate(() => document.fonts.ready);
      const look = await page.evaluate(() => {
        const { scrollWidth, scrollHeight } = document.documentElement;
        const seen = (what) => [...document.querySelectorAll(what)].filter((one) => one.checkVisibility());
        const inside = (one) => {
          const { left, top, right, bottom } = one.getBoundingClientRect();
          return left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight;
        };
        return {
          across: scrollWidth - innerWidth,
          down: scrollHeight - innerHeight,
          squares: seen("#home .badges li").length,
          play: seen("#home .play").map((one) => getComputedStyle(one).backgroundImage.match(/\w+(?=\.svg)/)[0]),
          // A word that is too long would run out of its square.
          cut: seen("#home .badges li").filter((one) => one.scrollWidth > one.clientWidth).map((one) => one.textContent),
          outside: seen(".top button, .top a, #home button, #home a").filter((one) => !inside(one)).map((one) => one.textContent),
          low: seen(".top a, #home button, #home a").filter((one) => one.offsetHeight < 34).map((one) => one.textContent),
        };
      });
      assert.deepEqual(look, { across: 0, down: 0, squares: 12, play: [name], cut: [], outside: [], low: [] }, `${width} by ${height}, ${name}`);
    }
    await close(page);
  }
});

test("a call starts at once, and the safety page has the small print", async () => {
  const a = await open();
  await a.click("#home [data-do=about]");
  assert.equal(await a.textContent("#about-title"), "Extremely post-quantum privacy features");
  assert.match(await a.textContent("#about"), /about 1 in 5 can’t connect/);
  await a.waitForSelector("#about .donate");
  await a.click("#about [data-do=close]");
  await a.click("[data-do=start]");
  await until(a, "invite");
  assert.equal(await a.locator("dialog[open]").count(), 0, "no window is in the way");
  await close(a);
});

// ---- QR codes --------------------------------------------------------------------------------

/** Starts a call, and saves the picture of its QR code. */
async function invite(page) {
  await page.click("[data-do=start]");
  await page.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  assert.equal(await page.textContent("#qr-share"), "Save QR", "this browser can't share anything");
  const [file] = await Promise.all([page.waitForEvent("download"), page.click("[data-do=qr-share]")]);
  assert.equal(file.suggestedFilename(), "tailzap.png");
  return readFileSync(await file.path());
}

/** A code that has nothing to do with us. */
const stranger = readFileSync(new URL("media/stranger.png", import.meta.url));
const live = (page) => page.evaluate(() => window.cameras.filter(({ own }) => own.readyState === "live").length);
const note = (page, text) => page.waitForFunction((text) => document.querySelector("#scan-note").textContent === text, text, { timeout: 15_000 });

test("a QR code in front of the camera opens the call", async () => {
  const a = await open();
  const picture = await invite(a);
  const b = await open(server.url, { before: holds });
  await b.evaluate((picture) => window.hold(picture), stranger.toString("base64"));
  await b.click("#home [data-do=scan]");
  await note(b, "This QR code is not from tailzap.");
  assert.equal(await live(b), 1, "it goes on looking");
  assert.deepEqual(await b.evaluate(() => window.seen.asked), ["video"], "nobody asks for the microphone");
  assert.deepEqual(await b.evaluate(() => window.cameras.map(({ side }) => side)), ["environment"]);
  await b.evaluate((picture) => window.hold(picture), picture.toString("base64"));
  await until(b, "join");
  assert.equal(await b.isVisible("#scan"), false);
  assert.equal(await live(b), 0, "the camera is off again");
  await b.click("[data-do=join]");
  await Promise.all([until(a, "call"), until(b, "call")]);
  await flowing(a, b);
  assert.deepEqual([...a.problems, ...b.problems], []);
  await close(a, b);
});

test("the scanner's camera goes off when nobody needs it", async () => {
  const b = await open(server.url, { before: holds });
  const scan = async () => {
    await b.click("#home [data-do=scan]");
    await b.waitForFunction(() => document.querySelector("#scan-view").videoWidth > 0);
    assert.equal(await live(b), 1);
  };
  const off = () => b.waitForFunction(() => window.cameras.every(({ own }) => own.readyState === "ended"));
  await scan();
  await b.click("#scan [data-do=close]");
  await off();
  await scan();
  await b.keyboard.press("Escape");
  await off();
  // While the person looks at something else, and on again when they come back.
  await scan();
  const hide = (hidden) =>
    b.evaluate((hidden) => {
      Object.defineProperty(document, "hidden", { value: hidden, configurable: true });
      document.dispatchEvent(new Event("visibilitychange"));
    }, hidden);
  await hide(true);
  await off();
  await hide(false);
  await b.waitForFunction(() => window.cameras.at(-1).own.readyState === "live");
  await b.click("#scan [data-do=close]");
  await off();
  // Someone who says no can still use a picture.
  await b.evaluate(() => (window.refuse = "NotAllowedError"));
  await b.click("#home [data-do=scan]");
  await note(b, "Your browser blocks the camera. Allow it in the site settings.");
  assert.equal(await b.isVisible("#scan-allow"), false, "only the app can open those settings");
  assert.ok(await b.isVisible("[data-do=scan-picture]"));
  await close(b);
});

test("a picture of a QR code opens the call too", async () => {
  const a = await open();
  const picture = await invite(a);
  const b = await open(server.url, { before: `(${spy})(); navigator.mediaDevices.getUserMedia = async () => { throw new DOMException("none", "NotFoundError"); };` });
  await b.click("#home [data-do=scan]");
  await note(b, "There is no camera here.");
  const choose = async (buffer) => {
    const [chooser] = await Promise.all([b.waitForEvent("filechooser"), b.click("[data-do=scan-picture]")]);
    assert.equal(chooser.isMultiple(), false);
    await chooser.setFiles({ name: "any.png", mimeType: "image/png", buffer });
  };
  await choose(readFileSync(new URL("people/ana.jpg", import.meta.url)));
  await note(b, "There is no QR code in this picture.");
  await choose(Buffer.from("not a picture"));
  await note(b, "There is no QR code in this picture.");
  await choose(stranger);
  await note(b, "This QR code is not from tailzap.");
  await choose(picture);
  await until(b, "join");
  assert.equal(await b.isVisible("#scan"), false);
  await close(a, b);
});

test("the QR code can be copied and shared as a picture", async () => {
  const sharing = () => {
    navigator.canShare = ({ files }) => files?.[0]?.type === "image/png";
    navigator.share = async (what) => void (window.shared = what);
  };
  const a = await open(server.url, { before: `(${spy})(); (${sharing})();`, locale: "es-ES" });
  await a.click("[data-do=start]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  assert.equal(await a.textContent("#qr-share"), "Compartir QR");
  await a.click("[data-do=qr-copy]");
  await a.waitForFunction(() => document.querySelector("#qr-copy").textContent === "Copiado");
  const copied = await a.evaluate(async () => {
    const [item] = await navigator.clipboard.read();
    const bytes = new Uint8Array(await (await item.getType("image/png")).arrayBuffer());
    return btoa(Array.from(bytes, (byte) => String.fromCharCode(byte)).join(""));
  });
  await a.waitForFunction(() => document.querySelector("#qr-copy").textContent === "Copiar QR");
  await a.click("[data-do=qr-share]");
  const shared = await a.waitForFunction(() => window.shared && { count: window.shared.files.length, name: window.shared.files[0].name, size: window.shared.files[0].size });
  const { count, name, size } = await shared.jsonValue();
  assert.deepEqual([count, name], [1, "tailzap.png"]);
  assert.ok(size > 10_000, `${size} bytes`);
  // What was copied leads to the same call.
  const b = await open();
  await b.click("#home [data-do=scan]");
  await b.setInputFiles("#scan-file", { name: "copied.png", mimeType: "image/png", buffer: Buffer.from(copied, "base64") });
  await until(b, "join");
  await b.click("[data-do=join]");
  await Promise.all([until(a, "call"), until(b, "call")]);
  assert.deepEqual([...a.problems, ...b.problems], []);
  await close(a, b);
});
