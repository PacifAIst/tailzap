// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// Things to wear and backgrounds, on a person who doesn't exist and is exactly where the test puts them.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { serve } from "./server.mjs";
import { arrived, as, flowing, launch, meet, person, spy, stage, until } from "./browser.mjs";

const SIZE = { width: 270, height: 360 };
const [HAT, CROWN, SHADES, CHAIN] = [0, 1, 5, 10];
/** Nobody has a wall like this, and no background has this colour. */
const WALL = "#00ff00";

let server, browser;
before(async () => {
  server = await serve({ page: true });
  browser = await launch();
});
after(async () => {
  await browser.close();
  await server.stop();
});

const plain = (link) => person(browser, link ?? server.url, { before: spy });
/** Opens the page as a person who sits in a room with an unusual wall. */
const model = (pose = {}, more = "", link = server.url) =>
  person(browser, link, {
    before: as("leo", { size: SIZE, more: `window.pose = ${JSON.stringify(pose)}; window.wall = "${WALL}"; ${more}` }),
  });
const close = (...pages) => Promise.all(pages.map((page) => page.context().close()));

/** Opens a tray and waits until the tracker is ready. */
async function openTray(page, button, note) {
  await page.click(button);
  await page.waitForFunction((note) => !/^Loading/.test(document.querySelector(note).textContent), note, { timeout: 30_000 });
}
const openCloset = (page) => openTray(page, "#wear", "#closet-note");
const openPlaces = (page) => openTray(page, "#place", "#places-note");

/** The middle of everything in one colour in the picture from the other side, from 0 to 1, and how much it is. */
const look = (page, color) =>
  page.evaluate((color) => {
    const video = document.querySelector("#them");
    const [width, height] = [135, 180];
    const pen = Object.assign(document.createElement("canvas"), { width, height }).getContext("2d");
    pen.drawImage(video, 0, 0, width, height);
    const { data } = pen.getImageData(0, 0, width, height);
    const test = {
      blue: (r, g, b) => b > 130 && b > r + 60 && b > g + 60,
      wall: (r, g, b) => g > 180 && r < 110 && b < 110,
    }[color];
    const sum = [0, 0, 0];
    for (let at = 0; at < data.length; at += 4) {
      if (test(...data.subarray(at, at + 3))) {
        const point = at / 4;
        sum[0]++;
        sum[1] += (point % width) + 0.5;
        sum[2] += Math.floor(point / width) + 0.5;
      }
    }
    return { share: sum[0] / (width * height), x: sum[1] / sum[0] / width, y: sum[2] / sum[0] / height };
  }, color);

async function wait(page, color, what, test) {
  let last;
  for (let tries = 0; tries < 80; tries++) {
    last = await look(page, color);
    if (test(last)) return last;
    await page.waitForTimeout(250);
  }
  assert.fail(`${what}: ${JSON.stringify(last)}`);
}
const hatIsOn = (page, what = "the hat is on") => wait(page, "blue", what, ({ share }) => share > 0.02);
const hatIsOff = (page, what = "the hat is off") => wait(page, "blue", what, ({ share }) => share < 0.002);

/** Where something on the photo is when the photo moves from one pose to another, in points. */
function moved({ x, y }, from, to) {
  const middle = ({ x = 0, y = 0 }) => [SIZE.width / 2 + x * SIZE.height, SIZE.height / 2 + y * SIZE.height];
  const [[a, b], [c, d]] = [middle(from), middle(to)];
  const scale = (to.large ?? 1) / (from.large ?? 1);
  const turn = (((to.turn ?? 0) - (from.turn ?? 0)) * Math.PI) / 180;
  const [right, down] = [(x - a) * scale, (y - b) * scale];
  return { x: c + right * Math.cos(turn) - down * Math.sin(turn), y: d + right * Math.sin(turn) + down * Math.cos(turn) };
}

test("a hat follows the head, on the other person's screen too", async () => {
  const poses = [
    { large: 0.72, y: 0.1 },
    { large: 0.6, x: 0.09, y: 0.03 },
    { large: 0.66, x: -0.07, y: 0.14, turn: 14 },
    { large: 0.8, x: 0.02, y: 0.16, turn: -10 },
  ];
  const a = await model(poses[0], `window.wall = "#8a8f98";`);
  const { b } = await meet(a, plain);
  await flowing(b);
  await hatIsOff(b, "there is no hat yet");
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  assert.equal(await a.getAttribute(`#wear-${HAT}`, "aria-pressed"), "true");
  await hatIsOn(b);
  await a.waitForTimeout(800);
  const first = await look(b, "blue");
  const start = { x: first.x * SIZE.width, y: first.y * SIZE.height };
  for (const pose of poses.slice(1)) {
    await a.evaluate((pose) => (window.pose = pose), pose);
    const real = moved(start, poses[0], pose);
    const near = (hat) => hat.share > 0.02 && Math.hypot(hat.x * SIZE.width - real.x, hat.y * SIZE.height - real.y) < 0.04 * SIZE.height;
    await wait(b, "blue", `the hat should be at ${JSON.stringify(real)}`, near);
  }
  await a.click("#undress");
  await hatIsOff(b);
  await flowing(b);
  assert.deepEqual([...a.problems, ...b.problems], []);
  await close(a, b);
});

test("one thing for each place", async () => {
  const a = await model();
  const { b } = await meet(a, plain);
  await openCloset(a);
  const worn = () => a.$$eval("#closet [aria-pressed=true]", (buttons) => buttons.map((button) => button.id));
  for (const item of [HAT, SHADES, CHAIN]) await a.click(`#wear-${item}`);
  assert.deepEqual(await worn(), [`wear-${HAT}`, `wear-${SHADES}`, `wear-${CHAIN}`]);
  await hatIsOn(b);
  await a.click(`#wear-${CROWN}`);
  assert.deepEqual(await worn(), [`wear-${CROWN}`, `wear-${SHADES}`, `wear-${CHAIN}`]);
  await wait(b, "blue", "the crown has taken its place", ({ share }) => share < 0.01);
  for (const item of [CROWN, SHADES, CHAIN]) await a.click(`#wear-${item}`);
  assert.deepEqual(await worn(), []);
  assert.equal(await a.isVisible("#undress"), false);
  await flowing(b);
  await close(a, b);
});

test("changing clothes all the time doesn't stop the picture", async () => {
  const a = await model();
  const { b } = await meet(a, plain);
  await openCloset(a);
  for (let time = 0; time < 10; time++) {
    await a.click(`#wear-${HAT}`);
    await a.waitForTimeout(time % 3 === 0 ? 1_200 : 250);
  }
  assert.equal(await a.isVisible("#undress"), false);
  await hatIsOff(b, "nothing is left");
  await flowing(b);
  assert.equal(await stage(b), "call");
  await close(a, b);
});

test("someone whose face can't be seen is told so", async () => {
  const a = await model();
  const { b } = await meet(a, plain);
  const note = (text) => a.waitForFunction((text) => document.querySelector("#call-note").textContent === text, text, { timeout: 20_000 });
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  await hatIsOn(b);
  await a.evaluate(() => (window.pose = { gone: true }));
  await note("tailzap can’t see your face");
  await hatIsOff(b, "no hat without a head");
  await a.evaluate(() => (window.pose = { large: 0.8 }));
  await note("");
  await hatIsOn(b, "the hat is back");
  await close(a, b);
});

const asleep = `window.asleep = false; Object.defineProperty(Document.prototype, "hidden", { get: () => window.asleep });`;
const sleep = (page, asleep) =>
  page.evaluate((asleep) => {
    window.asleep = asleep;
    document.dispatchEvent(new Event("visibilitychange"));
  }, asleep);

test("in the background, the camera's own picture goes out", async () => {
  // Browsers stop drawing then, so the dressed picture would stand still.
  const a = await model({}, asleep);
  const { b } = await meet(a, plain);
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  await hatIsOn(b);
  await sleep(a, true);
  await hatIsOff(b, "the plain picture");
  await flowing(b);
  await sleep(a, false);
  await hatIsOn(b, "the hat is back");
  await close(a, b);
});

test("the hat stays on when the camera goes off and on, and in the next call", async () => {
  const a = await model();
  const { b } = await meet(a, plain);
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  await hatIsOn(b);
  await a.click("#camera");
  await b.waitForSelector("#them-dark", { state: "visible" });
  await a.click("#camera");
  await b.waitForSelector("#them-dark", { state: "hidden" });
  await hatIsOn(b, "the hat is still on");
  await b.click("[data-do=end]");
  await Promise.all([until(a, "over"), until(b, "over")]);
  await b.click("#over-first");
  await a.click("#over-first");
  await Promise.all([until(a, "call"), until(b, "call")]);
  await hatIsOn(b, "the hat is on again");
  await close(a, b);
});

test("all eight backgrounds hide the wall and leave the person", async () => {
  const a = await model({ large: 0.7, y: 0.15 });
  const { b } = await meet(a, plain);
  const wall = await wait(b, "wall", "the wall can be seen at first", ({ share }) => share > 0.2);
  await openPlaces(a);
  assert.equal(await a.textContent("#places-note"), "Your real room is never sent while one of these is on.");
  /** The person's shirt and face: a small picture of the middle. */
  const middle = () =>
    b.evaluate(() => {
      const pen = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d");
      const video = document.querySelector("#them");
      // Around the nose.
      pen.drawImage(video, video.videoWidth * 0.46, video.videoHeight * 0.55, video.videoWidth * 0.08, video.videoHeight * 0.06, 0, 0, 1, 1);
      return [...pen.getImageData(0, 0, 1, 1).data.slice(0, 3)];
    });
  const nose = await middle();
  const seen = new Set();
  for (let place = 0; place < 8; place++) {
    await a.click(`#place-${place}`);
    assert.equal(await a.getAttribute(`#place-${place}`, "aria-pressed"), "true");
    // A soft background keeps the colour of the wall, but not its edges.
    if (place > 0) await wait(b, "wall", `background ${place} hides the wall`, ({ share }) => share < 0.004);
    await b.waitForTimeout(1_000);
    const now = await middle();
    assert.ok(Math.max(...now.map((value, at) => Math.abs(value - nose[at]))) < 22, `background ${place} changes the face: ${nose} ${now}`);
    seen.add(
      await b.evaluate(() => {
        const pen = Object.assign(document.createElement("canvas"), { width: 4, height: 3 }).getContext("2d");
        pen.drawImage(document.querySelector("#them"), 0, 0, 4, 3);
        return [...pen.getImageData(0, 0, 4, 1).data].map((value) => value >> 4).join(" ");
      }),
    );
    await flowing(b);
  }
  assert.equal(seen.size, 8, "all of them look different");
  await a.click("#home-again");
  await wait(b, "wall", "the wall is back", ({ share }) => share > wall.share * 0.8);
  assert.deepEqual([...a.problems, ...b.problems], []);
  await close(a, b);
});

/** Looks at every picture that the other person gets, and remembers the most wall. */
const watching = `{
  window.leak = 0; window.looked = 0;
  const video = document.querySelector("#them");
  const [width, height] = [68, 90];
  const pen = Object.assign(document.createElement("canvas"), { width, height }).getContext("2d", { willReadFrequently: true });
  const look = () => {
    pen.drawImage(video, 0, 0, width, height);
    const { data } = pen.getImageData(0, 0, width, height);
    let count = 0;
    for (let at = 0; at < data.length; at += 4) if (data[at + 1] > 180 && data[at] < 110 && data[at + 2] < 110) count++;
    window.leak = Math.max(window.leak, count / (width * height));
    window.looked++;
    video.requestVideoFrameCallback(look);
  };
  video.requestVideoFrameCallback(look);
}`;
/** The same, from the very first picture. */
const guard = `addEventListener("DOMContentLoaded", () => ${watching});`;
const leaked = async (page, what) => {
  const leak = await page.evaluate(() => window.leak);
  assert.ok(leak < 0.004, `${what}: ${(leak * 100).toFixed(1)} % of a picture was wall`);
};

test("with a background on, nobody ever sees the room", async () => {
  // The person has chosen the beach in an earlier call.
  const beach = `localStorage.setItem("tailzap.backdrop", "2");`;
  const a = await model({ large: 0.7, y: 0.15 }, `${asleep} ${beach}`);
  const { b } = await meet(a, (link) => person(browser, link, { before: `(${spy})(); ${guard}` }));
  await flowing(b);
  assert.equal(await a.getAttribute("#place-2", "aria-pressed"), "true");
  await b.waitForFunction(() => window.looked > 20);
  await leaked(b, "from the start");
  // Another background, something to wear, and the camera off and on.
  await openPlaces(a);
  await a.click("#place-6");
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  await a.click("#place");
  for (const place of [1, 7, 3]) {
    await a.click(`#place-${place}`);
    await a.waitForTimeout(350);
  }
  await a.click("#camera");
  await b.waitForSelector("#them-dark", { state: "visible" });
  await a.click("#camera");
  await b.waitForSelector("#them-dark", { state: "hidden" });
  await flowing(b);
  await leaked(b, "after changes");
  // The page goes to the background. The picture stands still, and doesn't go back to the camera's own.
  await sleep(a, true);
  await a.waitForTimeout(1_500);
  await leaked(b, "in the background");
  await sleep(a, false);
  await flowing(b);
  // The next call.
  await b.click("[data-do=end]");
  await Promise.all([until(a, "over"), until(b, "over")]);
  await b.click("#over-first");
  await a.click("#over-first");
  await Promise.all([until(a, "call"), until(b, "call")]);
  await flowing(b);
  await leaked(b, "in the next call");
  await close(a, b);
});

test("a background that breaks switches the camera off", async () => {
  const workers = `window.workers = []; window.Worker = class extends Worker { constructor(...all) { super(...all); window.workers.push(this); } };`;
  const a = await model({ large: 0.7, y: 0.15 }, `${workers} localStorage.setItem("tailzap.backdrop", "4");`);
  const { b } = await meet(a, (link) => person(browser, link, { before: `(${spy})(); ${guard}` }));
  await flowing(b);
  await a.evaluate(() => window.workers.at(-1).dispatchEvent(new ErrorEvent("error")));
  await b.waitForSelector("#them-dark", { state: "visible" });
  assert.equal(await a.textContent("#call-note"), "Your background doesn’t work here, so your camera is off.");
  await leaked(b, "after it broke");
  // The person may still decide to show the room.
  await a.click("#camera");
  await b.waitForSelector("#them-dark", { state: "hidden" });
  await wait(b, "wall", "the real room", ({ share }) => share > 0.2);
  assert.equal(await a.textContent("#call-note"), "");
  await close(a, b);
});

test("when a phone takes the graphics card away, everything comes back", async () => {
  // Every context that the page makes, so that the test can take them away.
  const contexts = `window.contexts = []; { const get = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function (...all) { const made = get.apply(this, all); if (all[0] === "webgl2" && made && !contexts.includes(made)) contexts.push(made); return made; }; }`;
  const a = await model({ large: 0.7, y: 0.15 }, contexts);
  const { b } = await meet(a, (link) => person(browser, link, { before: `(${spy})();` }));
  await openPlaces(a);
  await a.click("#place-5");
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  await hatIsOn(b);
  await wait(b, "wall", "the wall is hidden", ({ share }) => share < 0.004);
  await b.evaluate(watching);
  await a.evaluate(() => window.contexts.at(-1).getExtension("WEBGL_lose_context").loseContext());
  await a.waitForFunction((count) => window.contexts.length > count, await a.evaluate(() => window.contexts.length - 1));
  await a.waitForTimeout(1_500);
  await flowing(b);
  await hatIsOn(b, "the hat is back");
  await leaked(b, "while everything was made again");
  assert.equal(await a.getAttribute("#place-5", "aria-pressed"), "true");
  // A second time in a row means that it doesn't work here.
  await a.evaluate(() => window.contexts.at(-1).getExtension("WEBGL_lose_context").loseContext());
  await b.waitForSelector("#them-dark", { state: "visible" });
  await leaked(b, "after the second time");
  await close(a, b);
});

test("a background that never loads keeps the camera's picture here", async () => {
  const context = `localStorage.setItem("tailzap.backdrop", "5");`;
  const a = await model({ large: 0.7, y: 0.15 }, context);
  await a.route("**/networks/person.tflite", (route) => route.abort());
  await a.reload();
  const { b } = await meet(a, (link) => person(browser, link, { before: `(${spy})(); ${guard}` }));
  await b.waitForSelector("#them-dark", { state: "visible" });
  assert.equal(await a.textContent("#call-note"), "Your background doesn’t work here, so your camera is off.");
  await b.waitForTimeout(1_000);
  await leaked(b, "without the network");
  await close(a, b);
});

test("nothing is loaded until someone wants it, and a call works without it", async () => {
  const a = await model();
  const asked = [];
  a.on("request", (request) => asked.push(new URL(request.url()).pathname));
  await a.route("**/tz_face_bg.wasm", (route) => route.abort());
  const { b } = await meet(a, plain);
  await flowing(b);
  assert.deepEqual(asked.filter((path) => /face|voice|network/.test(path)), []);
  await a.click("#wear");
  await a.waitForFunction(() => document.querySelector("#closet-note").textContent.startsWith("This did not load"));
  await a.click(`#wear-${HAT}`);
  assert.equal(await a.getAttribute(`#wear-${HAT}`, "aria-pressed"), "false");
  await flowing(b);
  assert.ok((await arrived(b)).decoded > 0);
  await close(a, b);
});
