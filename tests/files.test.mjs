// Files between two browser windows.
import assert from "node:assert/strict";
import { createHash, randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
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
  // When a key is thrown away, a few pieces in a row can't be opened any more.
  await a.evaluate(() => {
    let count = 0;
    window.lose = () => (count += 1) % 37 < 3;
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
    window.told = { shared: [], calls: [], files: {} };
    window.tailzapApp = {
      share: (text) => window.told.shared.push(text),
      copy: () => {},
      open: () => false,
      inCall: (on) => window.told.calls.push(on),
      begin: (name, size) => ((window.told.files[name] = { size, parts: "", done: false }), 7),
      write: (id, text) => ((Object.values(window.told.files).at(-1).parts += atob(text)), id === 7),
      end: () => (Object.values(window.told.files).at(-1).done = true),
    };
  };
  const a = await open();
  await a.click("[data-do=start]");
  await a.click("[data-do=direct-ok]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  const b = await open(await a.inputValue("#link"), `(${spy})(); (${app})();`);
  assert.equal(await b.evaluate(() => document.body.dataset.app), "yes");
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
  assert.equal((await b.evaluate(() => window.told.calls)).at(-1), true);
  await b.click("#chat [data-do=chat]");
  await b.click("#end");
  await until(b, "over");
  assert.equal((await b.evaluate(() => window.told.calls)).at(-1), false);
  // A link of its own.
  await b.click("#over-second");
  await b.click("[data-do=start]");
  if (await b.isVisible("#direct")) await b.click("[data-do=direct-ok]");
  await b.click("#share");
  const [shared] = await b.evaluate(() => window.told.shared);
  assert.equal(shared, await b.inputValue("#link"));
  await close(a, b);
});
