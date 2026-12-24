// Things to wear, on a made-up person whose head is exactly where the test puts it.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";
import { serve } from "./server.mjs";
import { arrived, flowing, launch, meet, person, spy, stage, until } from "./browser.mjs";

const SIZE = { width: 240, height: 320 };
const FACE = readFileSync(new URL("person/average-face.obj", import.meta.url), "utf8");
const PERSON = readFileSync(new URL("person/person.js", import.meta.url), "utf8");
const [HAT, CROWN, SHADES, CHAIN] = [0, 1, 5, 10];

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
/** Opens the page as the made-up person. */
const model = (pose, more = "") =>
  person(browser, server.url, {
    before: `(${spy})(); ${PERSON}; window.pose = ${JSON.stringify(pose)};
      standIn(${JSON.stringify(FACE)}, {}, ${JSON.stringify(SIZE)}); ${more}`,
  });
const close = (...pages) => Promise.all(pages.map((page) => page.context().close()));

/** Opens the closet and waits until the tracker is ready. */
async function openCloset(page) {
  await page.click("#wear");
  await page.waitForFunction(() => document.querySelector("#closet-note").textContent === "", null, { timeout: 30_000 });
}

/** The middle of everything blue in the picture from the other side, from 0 to 1, and how much it is. */
const blue = (page) =>
  page.evaluate(() => {
    const video = document.querySelector("#them");
    const [width, height] = [120, 160];
    const pen = Object.assign(document.createElement("canvas"), { width, height }).getContext("2d");
    pen.drawImage(video, 0, 0, width, height);
    const { data } = pen.getImageData(0, 0, width, height);
    const sum = [0, 0, 0];
    for (let at = 0; at < data.length; at += 4) {
      const [r, g, b] = data.subarray(at, at + 3);
      if (b > 130 && b > r + 60 && b > g + 60) {
        const point = at / 4;
        sum[0]++;
        sum[1] += (point % width) + 0.5;
        sum[2] += Math.floor(point / width) + 0.5;
      }
    }
    return { share: sum[0] / (width * height), x: sum[1] / sum[0] / width, y: sum[2] / sum[0] / height };
  });

async function wait(page, what, test) {
  let last;
  for (let tries = 0; tries < 80; tries++) {
    last = await blue(page);
    if (test(last)) return last;
    await page.waitForTimeout(250);
  }
  assert.fail(`${what}: ${JSON.stringify(last)}`);
}

/** Where a camera sees the middle of the hat, from 0 to 1. */
function hatOf({ yaw = 0, x = 0, y = 0, far }) {
  const turn = (yaw * Math.PI) / 180;
  const [high, deep] = [13.4, -3.2];
  const at = [x + deep * Math.sin(turn), y + high, -far + deep * Math.cos(turn)];
  const zoom = 0.816 * SIZE.height;
  return { x: 0.5 + ((at[0] / -at[2]) * zoom) / SIZE.width, y: 0.5 - ((at[1] / -at[2]) * zoom) / SIZE.height };
}

test("a hat follows the head, on the other person's screen too", async () => {
  const poses = [
    { yaw: 0, x: 0, y: -5, far: 55 },
    { yaw: 25, x: 7, y: -9, far: 60 },
    { yaw: -20, x: -6, y: -4, far: 50 },
  ];
  const a = await model(poses[0]);
  const { b } = await meet(a, plain);
  await flowing(b);
  assert.ok((await blue(b)).share < 0.002, "there is no hat yet");
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  assert.equal(await a.getAttribute(`#wear-${HAT}`, "aria-pressed"), "true");
  for (const pose of poses) {
    await a.evaluate((pose) => (window.pose = pose), pose);
    const real = hatOf(pose);
    const near = (hat) => hat.share > 0.03 && Math.hypot(hat.x - real.x, hat.y - real.y) < 0.045;
    await wait(b, `the hat should be at ${JSON.stringify(real)}`, near);
  }
  await a.click("#undress");
  await wait(b, "the hat is off", ({ share }) => share < 0.002);
  await flowing(b);
  assert.deepEqual([...a.problems, ...b.problems], []);
  await close(a, b);
});

test("one thing for each place", async () => {
  const a = await model({ far: 55 });
  const { b } = await meet(a, plain);
  await openCloset(a);
  const worn = () => a.$$eval("#closet [aria-pressed=true]", (buttons) => buttons.map((button) => button.id));
  for (const item of [HAT, SHADES, CHAIN]) await a.click(`#wear-${item}`);
  assert.deepEqual(await worn(), [`wear-${HAT}`, `wear-${SHADES}`, `wear-${CHAIN}`]);
  await wait(b, "the hat is on", ({ share }) => share > 0.03);
  await a.click(`#wear-${CROWN}`);
  assert.deepEqual(await worn(), [`wear-${CROWN}`, `wear-${SHADES}`, `wear-${CHAIN}`]);
  await wait(b, "the crown has taken its place", ({ share }) => share < 0.01);
  for (const item of [CROWN, SHADES, CHAIN]) await a.click(`#wear-${item}`);
  assert.deepEqual(await worn(), []);
  assert.equal(await a.isVisible("#undress"), false);
  await flowing(b);
  await close(a, b);
});

test("changing clothes all the time doesn't stop the picture", async () => {
  const a = await model({ far: 55 });
  const { b } = await meet(a, plain);
  await openCloset(a);
  for (let time = 0; time < 10; time++) {
    await a.click(`#wear-${HAT}`);
    await a.waitForTimeout(time % 3 === 0 ? 1_200 : 250);
  }
  assert.equal(await a.isVisible("#undress"), false);
  await wait(b, "nothing is left", ({ share }) => share < 0.002);
  await flowing(b);
  assert.equal(await stage(b), "call");
  await close(a, b);
});

test("someone whose face can't be seen is told so", async () => {
  const a = await model({ far: 55 });
  const { b } = await meet(a, plain);
  const note = (text) => a.waitForFunction((text) => document.querySelector("#call-note").textContent === text, text, { timeout: 20_000 });
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  await wait(b, "the hat is on", ({ share }) => share > 0.03);
  await a.evaluate(() => (window.pose = { gone: true }));
  await note("tailzap can’t see your face");
  await wait(b, "no hat without a head", ({ share }) => share < 0.002);
  await a.evaluate(() => (window.pose = { far: 60 }));
  await note("");
  await wait(b, "the hat is back", ({ share }) => share > 0.02);
  await close(a, b);
});

test("in the background, the camera's own picture goes out", async () => {
  // Browsers stop drawing then, so the dressed picture would stand still.
  const asleep = `window.asleep = false; Object.defineProperty(Document.prototype, "hidden", { get: () => window.asleep });`;
  const a = await model({ far: 55 }, asleep);
  const { b } = await meet(a, plain);
  const sleep = (asleep) =>
    a.evaluate((asleep) => {
      window.asleep = asleep;
      document.dispatchEvent(new Event("visibilitychange"));
    }, asleep);
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  await wait(b, "the hat is on", ({ share }) => share > 0.03);
  await sleep(true);
  await wait(b, "the plain picture", ({ share }) => share < 0.002);
  await flowing(b);
  await sleep(false);
  await wait(b, "the hat is back", ({ share }) => share > 0.03);
  await close(a, b);
});

test("the hat stays on when the camera goes off and on, and in the next call", async () => {
  const a = await model({ far: 55 });
  const { b } = await meet(a, plain);
  await openCloset(a);
  await a.click(`#wear-${HAT}`);
  await wait(b, "the hat is on", ({ share }) => share > 0.03);
  await a.click("#camera");
  await b.waitForSelector("#them-dark", { state: "visible" });
  await a.click("#camera");
  await b.waitForSelector("#them-dark", { state: "hidden" });
  await wait(b, "the hat is still on", ({ share }) => share > 0.03);
  await b.click("[data-do=end]");
  await Promise.all([until(a, "over"), until(b, "over")]);
  await b.click("#over-first");
  await a.click("#over-first");
  await Promise.all([until(a, "call"), until(b, "call")]);
  await wait(b, "the hat is on again", ({ share }) => share > 0.03);
  await close(a, b);
});

test("nothing is loaded until someone wants it, and a call works without it", async () => {
  const a = await model({ far: 55 });
  const asked = [];
  a.on("request", (request) => asked.push(new URL(request.url()).pathname));
  await a.route("**/tz_face_bg.wasm", (route) => route.abort());
  const { b } = await meet(a, plain);
  await flowing(b);
  assert.deepEqual(asked.filter((path) => path.includes("face")), []);
  await a.click("#wear");
  await a.waitForFunction(() => document.querySelector("#closet-note").textContent.startsWith("This did not load"));
  await a.click(`#wear-${HAT}`);
  assert.equal(await a.getAttribute(`#wear-${HAT}`, "aria-pressed"), "false");
  await flowing(b);
  assert.ok((await arrived(b)).decoded > 0);
  await close(a, b);
});
