// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// Files between two browser windows.
import assert from "node:assert/strict";
import { createHash, randomBytes } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { after, before, test } from "node:test";
import { serve } from "./server.mjs";
import { flowing, launch, meet, person, spy, until } from "./browser.mjs";

let server, browser;
before(async () => {
  server = await serve({ page: true });
  browser = await launch();
});
after(async () => {
  await browser.close();
  await server.stop();
});

const open = (link, before = spy, more = {}) => person(browser, link ?? server.url, { before, ...more });
const close = (...pages) => Promise.all(pages.map((page) => page.context().close()));
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");

const give = (page, ...files) =>
  page.setInputFiles("#files", files.map(([name, buffer]) => ({ name, mimeType: "application/octet-stream", buffer })));
/** The line of a file in the chat. */
const line = (page, name) => page.locator(".file", { hasText: name });
const says = (page, name, text, timeout = 30_000) =>
  line(page, name).locator("small", { hasText: text }).waitFor({ timeout });
const press = (page, name, button) => line(page, name).getByRole("button", { name: button, exact: true }).click();
/** Saves a file, and returns its name and content. */
async function save(page, name) {
  const [download] = await Promise.all([page.waitForEvent("download"), press(page, name, "Save")]);
  return [download.suggestedFilename(), readFileSync(await download.path())];
}

test("a file arrives exactly as it was, but only after a yes", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  const content = Buffer.concat([Buffer.from("meow ".repeat(4_000)), randomBytes(3_300_000)]);
  await give(a, ["Playa, día 2 🏖️.jpg", content]);
  await says(b, "Playa", "3.3 MB. For you. Get it?");
  await says(a, "Playa", "Waiting for their yes");
  assert.ok(await b.isVisible("#chat"), "the question can be seen at once");
  await b.waitForTimeout(700);
  assert.equal(await a.evaluate(() => window.seen.bytes.files ?? 0), 0, "nothing was sent yet");
  await press(b, "Playa", "Get it");
  await says(b, "Playa", "Here, and checked");
  await says(a, "Playa", "They have it");
  const pieces = await a.evaluate(() => window.seen.pieces);
  assert.ok(pieces.length > 0 && pieces.every((piece) => !piece.includes("meow")), "the file was sent in the clear");
  const [name, got] = await save(b, "Playa");
  assert.equal(name, "Playa, día 2 🏖️.jpg");
  assert.equal(digest(got), digest(content));
  await flowing(a, b);
  assert.deepEqual([...a.problems, ...b.problems], []);
  await close(a, b);
});

test("many files at once, in both directions", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  const make = (side) => [0, 1, 32_767, 32_768, 32_769, 700_001].map((size) => [`${side}-${size}.bin`, randomBytes(size)]);
  const [fromA, fromB] = [make("a"), make("b")];
  await Promise.all([give(a, ...fromA), give(b, ...fromB)]);
  for (const [page, files] of [[b, fromA], [a, fromB]]) {
    for (const [name] of files) await press(page, name, "Get it");
  }
  for (const [page, files] of [[b, fromA], [a, fromB]]) {
    for (const [name, content] of files) {
      await says(page, name, "Here, and checked");
      const [as, got] = await save(page, name);
      assert.deepEqual([as, digest(got)], [name, digest(content)]);
    }
  }
  await close(a, b);
});

test("pieces that get lost are sent again", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  // When a key is thrown away, a few pieces in a row can't be opened any more. Not in a fixed rhythm: if every
  // 37th piece is lost and just 37 are left to send, it's the same one each time, and that never ends.
  await a.evaluate(() => {
    let [left, noise] = [30, 1];
    window.lose = () => {
      if (--left < -2) {
        noise = (noise * 48_271) % 2_147_483_647;
        left = 20 + (noise % 31);
      }
      return left <= 0;
    };
  });
  const content = randomBytes(6_000_000);
  await give(a, ["holes.zip", content]);
  await press(b, "holes.zip", "Get it");
  await says(b, "holes.zip", "Here, and checked", 90_000);
  const [, got] = await save(b, "holes.zip");
  assert.equal(digest(got), digest(content));
  await close(a, b);
});

test("both sides can say no, before and in the middle", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await give(a, ["one.pdf", randomBytes(10)], ["two.pdf", randomBytes(10)]);
  await press(b, "one.pdf", "No, thanks");
  await says(a, "one.pdf", "They didn’t take it.");
  await press(a, "two.pdf", "Cancel");
  await says(b, "two.pdf", "They took it back.");
  assert.equal(await line(b, "two.pdf").getByRole("button").count(), 0);
  // Slow enough to press a button meanwhile.
  await a.evaluate(() => {
    let count = 0;
    window.lose = () => (count += 1) > 20;
  });
  await give(a, ["three.pdf", randomBytes(9_000_000)], ["four.pdf", randomBytes(9_000_000)]);
  await press(b, "three.pdf", "Get it");
  await says(b, "three.pdf", "%");
  await press(b, "three.pdf", "Cancel");
  await says(b, "three.pdf", "Cancelled.");
  await says(a, "three.pdf", "They didn’t take it.");
  await press(b, "four.pdf", "Get it");
  await says(a, "four.pdf", "%");
  await press(a, "four.pdf", "Cancel");
  await says(b, "four.pdf", "They took it back.");
  await a.evaluate(() => (window.lose = undefined));
  const content = randomBytes(500_000);
  await give(a, ["five.pdf", content]);
  await press(b, "five.pdf", "Get it");
  await says(b, "five.pdf", "Here, and checked");
  assert.equal(digest((await save(b, "five.pdf"))[1]), digest(content));
  await close(a, b);
});

test("names can't play tricks, and programs come with a warning", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  const warning = (name) => line(b, name).locator(".warn");
  await give(a, ["holiday.jpg", randomBytes(9)], ["invoice.pdf.exe", randomBytes(9)], ["photo\u202Egpj.scr", randomBytes(9)]);
  await says(b, "holiday.jpg", "For you");
  assert.equal(await warning("holiday.jpg").isVisible(), false);
  assert.match(await warning("invoice.pdf.exe").textContent(), /can start a program/);
  assert.ok(await warning("invoice.pdf.exe").isVisible());
  // Turned around, the last name would look like "photorcs.jpg".
  await line(b, "gpj.scr").waitFor();
  assert.ok(!(await b.textContent("#talk")).includes("\u202E"));
  assert.ok(await warning("gpj.scr").isVisible());
  await close(a, b);
});

test("pictures are shown, but never opened as a page", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  const photo = readFileSync(new URL("people/mia.jpg", import.meta.url));
  await give(a, ["mia.jpg", photo], ["page.svg", Buffer.from("<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>")]);
  await press(b, "mia.jpg", "Get it");
  await press(b, "page.svg", "Get it");
  await says(b, "page.svg", "Here, and checked");
  await b.waitForFunction(() => document.querySelector(".file img")?.naturalWidth === 800);
  assert.equal(await line(b, "page.svg").locator("img").count(), 0);
  await close(a, b);
});

test("films and sounds can be played in the chat, one at a time", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  const read = (name) => readFileSync(new URL(`media/${name}`, import.meta.url));
  await give(a, ["song.mp3", read("song.mp3")], ["film.mp4", read("film.mp4")], ["broken.mp4", randomBytes(9_000)]);
  for (const name of ["song.mp3", "film.mp4", "broken.mp4"]) {
    await press(b, name, "Get it");
    await says(b, name, "Here, and checked");
  }
  // Both people can play them.
  for (const page of [a, b]) {
    const [song, film] = [line(page, "song.mp3").locator("audio"), line(page, "film.mp4").locator("video")];
    const plays = (player) => player.evaluate((it) => new Promise((done) => it.addEventListener("timeupdate", () => it.currentTime > 0.2 && done(it.duration))));
    const [long] = await Promise.all([plays(song), song.evaluate((it) => it.play())]);
    assert.ok(Math.abs(long - 2) < 0.2, `the song takes ${long} seconds`);
    await Promise.all([plays(film), film.evaluate((it) => it.play())]);
    assert.equal(await film.evaluate((it) => it.videoWidth), 320);
    assert.equal(await song.evaluate((it) => it.paused), true, "two at once are only noise");
    // What can't be played can still be saved.
    await line(page, "broken.mp4").locator("video").waitFor({ state: "detached" });
  }
  assert.equal(digest((await save(b, "film.mp4"))[1]), digest(read("film.mp4")));
  // After the call too, until the page is left.
  await line(b, "film.mp4").locator("video").evaluate((it) => ((it.currentTime = 0), it.play()));
  await b.click("#chat [data-do=chat]").catch(() => {});
  await a.click("#chat [data-do=chat]");
  await a.click("#end");
  await until(b, "over");
  const film = b.locator("#got-files .file", { hasText: "film.mp4" }).locator("video");
  assert.equal(await film.evaluate((it) => it.paused), true, "it stops with the call");
  await film.evaluate((it) => it.play());
  await flowingFilm(film);
  await close(a, b);
});

const flowingFilm = (film) =>
  film.evaluate((it) => new Promise((done) => it.addEventListener("timeupdate", () => it.currentTime > 0.1 && done())));

test("after the call, files can still be saved until the page is left", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  const content = randomBytes(80_000);
  await give(a, ["notes.txt", content]);
  await press(b, "notes.txt", "Get it");
  await says(b, "notes.txt", "Here, and checked");
  await a.click("[data-do=chat]:visible");
  await a.click("#end");
  await Promise.all([until(a, "over"), until(b, "over")]);
  assert.ok(await b.isVisible("#got"));
  assert.equal(await a.isVisible("#got"), false, "nothing came to this side");
  assert.equal(digest((await save(b, "notes.txt"))[1]), digest(content));
  await b.click("#over-second");
  assert.equal(await b.locator(".file").count(), 0, "it is forgotten");
  await close(a, b);
});

test("files can be dropped and pasted", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await a.evaluate(() => {
    const data = new DataTransfer();
    data.items.add(new File(["dropped"], "dropped.txt"));
    document.body.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: data }));
  });
  await says(b, "dropped.txt", "7 bytes. For you");
  await a.evaluate(() => {
    const data = new DataTransfer();
    data.items.add(new File(["pasted!"], "pasted.txt"));
    document.body.dispatchEvent(new ClipboardEvent("paste", { bubbles: true, cancelable: true, clipboardData: data }));
  });
  await says(b, "pasted.txt", "7 bytes. For you");
  await close(a, b);
});

test("a file that is too large stays here", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await a.evaluate(() => Object.defineProperty(Blob.prototype, "size", { get: () => 1.2e9 }));
  await give(a, ["film.mkv", randomBytes(9)]);
  await says(a, "film.mkv", "Too large. The most is 1 GB.");
  await b.waitForTimeout(500);
  assert.equal(await line(b, "film.mkv").count(), 0);
  await close(a, b);
});

test("the Android app saves files, shares links and stays awake", async () => {
  // What the app offers to the page, as in android/.
  const app = () => {
    window.told = { shared: [], calls: [], files: {}, codes: [] };
    window.tailzapApp = {
      language: () => window.told.language ?? "es",
      speak: (name) => (window.told.language = name),
      qr: (picture, share) => window.told.codes.push([atob(picture), share]) > 0,
      share: (text) => window.told.shared.push(text),
      copy: () => {},
      open: () => false,
      server: () => "tailzap.test",
      useServer: () => false,
      zap: () => (window.told.zaps = (window.told.zaps ?? 0) + 1),
      shrink: () => (window.told.small = (window.told.small ?? 0) + 1),
      busy: (how) => window.told.calls.push(how),
      begin: (name, size) => ((window.told.files[name] = { size, parts: "", done: false }), 7),
      picture: (name) => ((window.told.files[name] = { size: 0, parts: "", done: false, picture: true }), 7),
      full: (...how) => (window.told.full = how),
      speaker: () => dispatchEvent(new CustomEvent("tailzap-sound", { detail: (window.told.way = ((window.told.way ?? 0) + 1) % 3) })),
      paste: () => window.clip ?? "",
      write: (id, text) => ((Object.values(window.told.files).at(-1).parts += atob(text)), id === 7),
      end: () => (Object.values(window.told.files).at(-1).done = true),
    };
  };
  const a = await open();
  await a.click("[data-do=start]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  const b = await open(await a.inputValue("#link"), `(${spy})(); (${app})();`);
  await b.waitForSelector("[data-app=yes]");
  // The app remembers the language, because every server's page has a memory of its own.
  await until(b, "join");
  assert.equal(await b.textContent("#join [data-do=join]"), "Entrar con vídeo");
  await b.click("#speak-en");
  assert.equal(await b.evaluate(() => window.told.language), "en");
  await b.click("[data-do=join]");
  await Promise.all([until(a, "call"), until(b, "call")]);
  const content = randomBytes(1_000_001);
  await give(a, ["report.pdf", content]);
  await press(b, "report.pdf", "Get it");
  await says(b, "report.pdf", "Here, and checked");
  await press(b, "report.pdf", "Save");
  await b.waitForFunction(() => window.told.files["report.pdf"]?.done);
  const saved = await b.evaluate(() => window.told.files["report.pdf"]);
  assert.equal(saved.size, content.length);
  assert.equal(digest(Buffer.from(saved.parts, "latin1")), digest(content));
  assert.match(await b.textContent("#talk"), /Saved in your downloads/);
  assert.deepEqual([...new Set(await b.evaluate(() => window.told.calls))], [0, 1, 2], "first it waits, then it is in a call");
  // Where the sound comes out. Phones that play the voice like music let nobody choose.
  await b.click("#chat [data-do=chat]");
  const way = (detail) => b.evaluate((detail) => dispatchEvent(new CustomEvent("tailzap-sound", { detail })), detail);
  assert.equal(await b.isVisible("#speaker"), false, "nothing is known yet");
  await way(3);
  await b.waitForTimeout(100);
  assert.equal(await b.isVisible("#speaker"), false);
  await way(0);
  await b.waitForSelector("#speaker", { state: "visible" });
  assert.equal(await b.getAttribute("#speaker", "aria-label"), "Sound: Loudspeaker. Change it");
  await b.click("#speaker");
  await b.locator("#words .tells", { hasText: "Speaker at the ear" }).waitFor();
  assert.equal(await b.getAttribute("#speaker", "aria-label"), "Sound: Speaker at the ear. Change it");
  await b.click("#speaker");
  await b.locator("#words .tells", { hasText: "Headset" }).waitFor();
  // A picture of the call goes to the other pictures of the phone.
  await b.click("#shot");
  await b.locator("#words .tells", { hasText: "Picture saved in your gallery" }).waitFor();
  const shot = await b.evaluate(() => Object.entries(window.told.files).at(-1));
  assert.match(shot[0], /^tailzap 20.*\.jpg$/);
  assert.ok(shot[1].picture && shot[1].done && shot[1].parts.startsWith("\xff\xd8\xff"), "it is a JPEG file");
  // The app hides the bars of the phone.
  await b.click("#full");
  await b.waitForFunction(() => window.told.full?.[0] === true);
  await b.evaluate(() => void dispatchEvent(new Event("tailzap-back")));
  await b.waitForFunction(() => window.told.full[0] === false);
  await b.click("#chat-open");
  // The phone buzzes by itself, also when the app is in the background.
  await a.click("#chat [data-do=chat]");
  await a.click("#zap");
  await b.waitForFunction(() => window.told.zaps === 1);
  // Android's back button closes one thing after the other. The call only gets smaller.
  const back = () => b.evaluate(() => void dispatchEvent(new Event("tailzap-back")));
  await b.click("#lock");
  await back();
  await b.waitForSelector("#safety", { state: "hidden" });
  assert.ok(await b.isVisible("#chat"));
  await back();
  await b.waitForSelector("#chat", { state: "hidden" });
  await b.click("#splash");
  await back();
  await b.waitForSelector("#tray", { state: "hidden" });
  assert.equal(await b.evaluate(() => window.told.small), undefined);
  await back();
  await b.waitForFunction(() => window.told.small === 1);
  assert.equal(await b.evaluate(() => document.body.dataset.stage), "call");
  await b.click("#end");
  await until(b, "over");
  assert.equal((await b.evaluate(() => window.told.calls)).at(-1), 0);
  // A link of its own.
  await back();
  await until(b, "home");
  await b.click("[data-do=start]");
  await b.click("#share");
  const [shared] = await b.evaluate(() => window.told.shared);
  assert.equal(shared, await b.inputValue("#link"));
  await b.click("[data-do=qr-copy]");
  await b.waitForFunction(() => document.querySelector("#qr-copy").textContent === "Copied");
  await b.click("[data-do=qr-share]");
  await b.waitForFunction(() => window.told.codes.length === 2);
  for (const [at, [picture, share]] of (await b.evaluate(() => window.told.codes)).entries()) {
    assert.equal(picture.slice(1, 4), "PNG");
    assert.equal(share, at === 1);
  }
  await close(a, b);
});

test("the Android app asks for a server first, and for links", async () => {
  const app = () => {
    window.typed = [];
    window.tailzapApp = {
      server: () => "",
      useServer: (text) => (window.typed.push(text), text.includes(".")),
      open: (link) => {
        window.typed.push(link);
        const [, secret] = link.split("#");
        // Android shows the same page again, which only tells it about the new address.
        if (secret) location.hash = secret;
        return !!secret;
      },
      paste: () => window.clip,
      busy: () => {},
    };
  };
  const a = await open(undefined, `(${spy})(); (${app})();`);
  await until(a, "server");
  assert.equal(await a.isVisible("#server-back"), false);
  await a.fill("#server-name", "nothing");
  await a.press("#server-name", "Enter");
  await a.waitForFunction(() => document.querySelector("#server-problem").textContent.startsWith("This is not an address"));
  await a.fill("#server-name", " calls.example.org ");
  await a.click("#server-form button");
  await a.waitForFunction(() => document.querySelector("#server-problem").textContent === "");
  await a.click("#server [data-do=paste]");
  await a.fill("#paste-text", "hello");
  await a.press("#paste-text", "Enter");
  await a.waitForFunction(() => document.querySelector("#paste-problem").textContent === "This is not a tailzap link.");
  await a.evaluate(() => (window.clip = ""));
  await a.click("#paste-clip");
  await a.waitForFunction(() => document.querySelector("#paste-problem").textContent.startsWith("There is nothing to paste"));
  const link = "https://calls.example.org/#ASjDjfvJWUHrgL-dOlnJARKElaqftLDx1A2TViwI1rKBuU4";
  await a.evaluate((link) => (window.clip = ` ${link} `), link);
  await a.click("#paste-clip");
  await until(a, "join");
  assert.equal(await a.isVisible("#paste"), false, "the window is gone, so everybody sees what has happened");
  assert.deepEqual(await a.evaluate(() => window.typed), ["nothing", "calls.example.org", "hello", link]);
  assert.deepEqual(a.problems, []);
  await close(a);
});

test("the app brings its own page, and only the handshake goes to the server", async () => {
  // This server has no page at all. As in the app, every file comes from this side.
  const bare = await serve();
  const headers = {};
  for (const line of readFileSync(new URL("../dist/_headers", import.meta.url), "utf8").split("\n")) {
    const [, name, value] = /^ +([^:]+): (.*)$/.exec(line) ?? [];
    if (name) headers[name] = value;
  }
  const kinds = { html: "text/html", js: "text/javascript", css: "text/css", wasm: "application/wasm", svg: "image/svg+xml" };
  const foreign = [];
  const files = async (route) => {
    const { origin, pathname } = new URL(route.request().url());
    const name = pathname === "/" ? "index.html" : pathname.slice(1);
    const file = new URL(`../dist/${name}`, import.meta.url);
    if (origin !== bare.url.origin) foreign.push(route.request().url());
    if (origin !== bare.url.origin || !existsSync(file)) return route.abort();
    const contentType = kinds[name.split(".").at(-1)] ?? "application/octet-stream";
    return route.fulfill({ body: readFileSync(file), headers: { ...headers, "Content-Type": contentType } });
  };
  const enter = async (link) => {
    const context = await browser.newContext({
      // Pages from somewhere else need the last one to talk to a server on this computer. On the internet, they don't.
      permissions: ["camera", "microphone", "local-network-access"],
      hasTouch: true,
      viewport: { width: 390, height: 844 },
    });
    await context.route("**/*", files);
    const page = await context.newPage();
    page.problems = [];
    page.on("pageerror", (error) => page.problems.push(String(error)));
    await page.addInitScript(spy);
    await page.goto(String(link ?? bare.url));
    return page;
  };
  const a = await enter();
  const { b } = await meet(a, enter);
  await flowing(a, b);
  // The parts that load later: another worker and its network. (Tests can't answer for the sound thread.)
  await a.click("#place");
  await a.waitForFunction(() => document.querySelector("#places-note").textContent.startsWith("Your real room"));
  await a.click("#place-1");
  await flowing(b);
  assert.deepEqual([...a.problems, ...b.problems, ...foreign], []);
  await close(a, b);
  await bare.stop();
});
