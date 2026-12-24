// Two people in two browser windows, with the cameras that Chromium makes up for tests.
import assert from "node:assert/strict";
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
      // Draws in 3D without a graphics card too.
      "--enable-unsafe-swiftshader",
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
  const start = OscillatorNode.prototype.start;
  AudioScheduledSourceNode.prototype.start = AudioBufferSourceNode.prototype.start = function (...when) {
    window.seen.notes++;
    return start.apply(this, when);
  };
  const send = RTCDataChannel.prototype.send;
  RTCDataChannel.prototype.send = function (data) {
    window.seen.sent.push(new TextDecoder("latin1").decode(data));
    return send.call(this, data);
  };
};

/** What has arrived from the other person. */
export const arrived = (page) =>
  page.evaluate(async () => {
    const stats = [...(await window.seen.calls.at(-1).getStats()).values()];
    const of = (kind) => stats.find((entry) => entry.type === "inbound-rtp" && entry.kind === kind) ?? {};
    const codec = stats.find((entry) => entry.id === of("video").codecId)?.mimeType;
    return {
      codec,
      received: of("video").framesReceived ?? 0,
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
