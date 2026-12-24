// Two people in two browser windows, with the cameras that Chromium makes up for tests.
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { existsSync, readdirSync, readFileSync } from "node:fs";

const read = (name) => readFileSync(new URL(name, import.meta.url));

export function findChromium() {
  if (process.env.CHROMIUM) return process.env.CHROMIUM;
  const root = "/opt/pw-browsers";
  const own = (existsSync(root) ? readdirSync(root) : [])
    .filter((name) => /^chromium-\d+$/.test(name))
    .flatMap((name) => readdirSync(`${root}/${name}`).map((folder) => `${root}/${name}/${folder}/chrome`));
  // Google Chrome lives there on every Linux.
  return [...own, "/opt/google/chrome/chrome"].find(existsSync);
}

export async function launch(more = [], executablePath = findChromium()) {
  return chromium.launch({
    executablePath,
    channel: executablePath ? undefined : "chrome",
    // Without this, file names could only have English letters.
    env: { ...process.env, LC_ALL: "C.UTF-8" },
    args: [
      "--use-fake-device-for-media-stream",
      "--use-fake-ui-for-media-stream",
      "--autoplay-policy=no-user-gesture-required",
      // Draws in 3D without a graphics card too.
      "--enable-unsafe-swiftshader",
      ...more,
    ],
  });
}

/** Opens a page as a new person, and collects everything that goes wrong in it. */
export async function person(browser, url, { size = { width: 390, height: 844 }, scale = 1, touch = true, calm = false, before } = {}) {
  const context = await browser.newContext({
    viewport: size,
    deviceScaleFactor: scale,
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
  await a.waitForFunction(() => document.querySelector("#direct").open || document.body.dataset.stage !== "home");
  if (await a.isVisible("#direct")) await a.click("[data-do=direct-ok]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  const link = await a.inputValue("#link");
  const b = await open(link);
  await b.click("[data-do=join]");
  await Promise.all([until(a, "call"), until(b, "call")]);
  return { b, link };
}

/** Keeps hold of the browser objects that the page creates, so that a test can look at them. */
export const spy = () => {
  window.seen = { calls: [], sockets: [], sent: [], notes: 0 };
  const Call = window.RTCPeerConnection;
  window.RTCPeerConnection = class extends Call {
    constructor(...options) {
      super(...options);
      window.seen.calls.push(this);
    }
  };
  const Socket = window.WebSocket;
  window.WebSocket = class extends Socket {
    constructor(...options) {
      super(...options);
      window.seen.sockets.push(this);
    }
    send(data) {
      if (typeof data !== "string") window.seen.sent.push(new TextDecoder("latin1").decode(data));
      super.send(data);
    }
  };
  // How much was sent over each channel, and how often: "tailzap" for messages, "files" for files.
  window.seen.bytes = {};
  window.seen.pieces = [];
  const start = OscillatorNode.prototype.start;
  AudioScheduledSourceNode.prototype.start = AudioBufferSourceNode.prototype.start = function (...when) {
    window.seen.notes++;
    return start.apply(this, when);
  };
  const send = RTCDataChannel.prototype.send;
  RTCDataChannel.prototype.send = function (data) {
    window.seen.bytes[this.label] = (window.seen.bytes[this.label] ?? 0) + data.byteLength;
    if (this.label === "files") {
      if (window.seen.pieces.length < 3) window.seen.pieces.push(new TextDecoder("latin1").decode(data));
      // `lose` lets a test take away some of the pieces.
      if (window.lose?.()) return undefined;
    } else {
      window.seen.sent.push(new TextDecoder("latin1").decode(data));
    }
    return send.call(this, data);
  };
  const ask = navigator.mediaDevices?.getUserMedia;
  if (ask) {
    window.seen.asked = [];
    navigator.mediaDevices.getUserMedia = function (wish) {
      window.seen.asked.push(Object.keys(wish).sort().join(" and "));
      return ask.call(this, wish);
    };
  }
};

/** A person from `people` sits in front of the camera, instead of the test picture of the browser. */
export const as = (name, { size = { width: 360, height: 640 }, more = "" } = {}) =>
  `(${spy})(); ${read("people/camera.js")}
   standIn(${JSON.stringify(read(`people/${name}.jpg`).toString("base64"))}, ${JSON.stringify(size)}); ${more}`;

/** What has arrived from the other person. */
export const arrived = (page) =>
  page.evaluate(async () => {
    const stats = [...(await window.seen.calls.at(-1).getStats()).values()];
    const of = (kind) => stats.find((entry) => entry.type === "inbound-rtp" && entry.kind === kind) ?? {};
    const codec = stats.find((entry) => entry.id === of("video").codecId)?.mimeType;
    return {
      codec,
      received: of("video").framesReceived ?? 0,
      bytes: of("video").bytesReceived ?? 0,
      decoded: of("video").framesDecoded ?? 0,
      sound: of("audio").totalAudioEnergy ?? 0,
      time: document.querySelector("#them").currentTime,
    };
  });

/** Fails unless picture and sound are arriving right now. */
export async function flowing(...pages) {
  for (const page of pages) {
    const before = await arrived(page);
    let now = before;
    const more = () => ({
      picture: now.decoded > before.decoded + 10,
      movement: now.time > before.time + 0.3,
      sound: now.sound > before.sound,
    });
    for (let tries = 0; tries < 60 && !Object.values(more()).every(Boolean); tries++) {
      await page.waitForTimeout(250);
      now = await arrived(page);
    }
    assert.deepEqual(more(), { picture: true, movement: true, sound: true });
  }
}
