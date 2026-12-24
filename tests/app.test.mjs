// The real Android app on an emulated phone, in real calls with a browser on this computer.
//
// Needs an emulator that is running, with a web view of version 141 or newer, and the app on it, built for
// the certificate from android/test/certificate.sh. LAB_FOLDER says where that is. The job "phone" in
// .github/workflows/check.yml does all of this.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { after, before, test } from "node:test";
import { _android as android } from "playwright-core";
import { flowing, launch, person, spy, until } from "./browser.mjs";
import { serve } from "./server.mjs";

const PACKAGE = "io.github.pacifaist.tailzap";
const PORT = 8443;
/** This computer, as the emulated phone sees it. */
const HERE = `10.0.2.2:${PORT}`;
const LAB = process.env.LAB_FOLDER;
/** Android's number for the volume of music. The emulator plays a call at this volume, as some phones do. */
const MUSIC = 3;

const adb = (...words) => execFileSync("adb", words, { maxBuffer: 1 << 28, timeout: 60_000 });
const shell = (line) => adb("shell", line).toString();
const volume = () => Number(shell(`cmd media_session volume --stream ${MUSIC} --get`).match(/volume is (\d+)/)[1]);
const pressKey = (name) => shell(`input keyevent KEYCODE_${name}`);

/** How loud the phone's loudspeaker was during the last seconds, in decibels. Complete silence is -200. */
function loudness() {
  const time = (text) => Date.parse(`2026-${text.replace(" ", "T")}Z`);
  const now = time(shell("date '+%m-%d %H:%M:%S'").trim());
  let [speaker, listening] = [false, false];
  const levels = [-200];
  for (const line of shell("dumpsys media.audio_flinger").split("\n")) {
    if (/^\s*Output thread/.test(line)) [speaker, listening] = [false, false];
    if (/Output devices?:/.test(line)) speaker = /OUT_SPEAKER/.test(line);
    if (/Signal power history/.test(line)) listening = speaker && /1000\.0 ms/.test(line);
    // The time, and then the level in this second and in up to nine more.
    const [, start, numbers] = (listening && line.match(/^\s*(\d\d-\d\d [\d:.]+): (.*)/)) || [];
    for (const [second, level] of (numbers ?? "").replace(/sum\(.*/, "").match(/-?\d+\.\d+/g)?.entries() ?? []) {
      if (time(start) + second * 1_000 > now - 5_000) levels.push(Number(level));
    }
  }
  return Math.max(...levels);
}

/** Waits until something is true, and says what it was if it never is. */
async function eventually(look, isGood, what, seconds = 25) {
  let found;
  for (const end = Date.now() + seconds * 1_000; Date.now() < end; await new Promise((done) => setTimeout(done, 1_000))) {
    found = look();
    if (isGood(found)) return found;
  }
  return assert.fail(`${what}: ${found}`);
}

/** The page inside the app. */
async function inside() {
  const [phone] = await android.devices({ omitDriverInstall: true });
  return (await phone.webView({ pkg: PACKAGE })).page();
}

let server, browser, a, b, link;

before(async () => {
  const [key, certificate] = ["server.key", "server.pem"].map((name) => readFileSync(`${LAB}/${name}`, "utf8"));
  server = await serve({ page: true, host: "0.0.0.0", port: PORT, https: { key, certificate } });
  browser = await launch(["--ignore-certificate-errors"]);
  for (const permission of ["CAMERA", "RECORD_AUDIO", "POST_NOTIFICATIONS"]) {
    shell(`pm grant ${PACKAGE} android.permission.${permission}`);
  }
  // On slow computers, other apps on the phone get stuck, and Android would show that in front of everything.
  shell("settings put global hide_error_dialogs 1");
  // Android explains the whole screen once to everybody.
  shell("settings put secure immersive_mode_confirmations confirmed");
});

after(async () => {
  // Phones need a moment to turn a picture.
  await new Promise((done) => setTimeout(done, 3_000));
  try {
    writeFileSync(`${LAB}/call.png`, adb("exec-out", "screencap", "-p"));
  } catch {
    // Without a picture, the messages have to do.
  }
  await browser?.close();
  await server?.stop();
});

/** What went in and out so far, for the case that something doesn't. */
const numbers = (page) =>
  page.evaluate(async () => {
    const call = window.seen.calls.at(-1);
    const wanted = /^(framesEncoded|framesSent|framesReceived|framesDecoded|packetsSent|packetsReceived|totalAudioEnergy)$/;
    const lines = [...(await call.getStats()).values()]
      .filter(({ type }) => type.endsWith("bound-rtp") && !type.startsWith("remote"))
      .map((entry) => `${entry.type} ${entry.kind} ${Object.entries(entry).filter(([name]) => wanted.test(name)).map((pair) => pair.join(" ")).join(", ")}`);
    const cameras = document.querySelector("#me").srcObject?.getTracks().map((track) => `${track.kind} ${track.readyState}${track.muted ? " muted" : ""}`);
    return [document.body.dataset.stage, call.connectionState, `call ${window.seen.calls.length}`, `own ${cameras}`, ...lines].join("\n  ");
  });

/** Both are in the call, and see and hear each other. */
async function together() {
  await Promise.all([until(a, "call", 90_000), until(b, "call", 90_000)]);
  await flowing(a, b).catch(async (error) => {
    console.log(`browser: ${await numbers(a)}\napp: ${await numbers(b)}`);
    throw error;
  });
}

test("a link from another app opens the call, and both see and hear each other", async () => {
  a = await person(browser, `https://localhost:${PORT}/`, { before: spy });
  await a.click("[data-do=start]");
  await a.click("[data-do=direct-ok]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  link = (await a.inputValue("#link")).replace(`localhost:${PORT}`, HERE);
  shell(`am start -W -n ${PACKAGE}/.MainActivity -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT 'Come! ${link}'`);
  b = await inside();
  await until(b, "join", 60_000);
  // Once more, with a look at what the page does. The link is kept.
  await b.addInitScript(spy);
  await b.reload();
  await until(b, "join", 60_000);
  await b.click("[data-do=join]");
  await together();
});

test("the keys at the side change how loud the other person is", async () => {
  await b.click("[data-do=same]");
  const before = await eventually(loudness, (level) => level > -75, "the loudspeaker's level");
  for (let i = 0; i < 4; i++) pressKey("VOLUME_UP");
  await eventually(loudness, (level) => level > before + 4, `louder than ${before}, at volume ${volume()}`);
  for (let i = 0; i < 40 && volume() > 0; i++) pressKey("VOLUME_DOWN");
  assert.equal(volume(), 0);
  await eventually(loudness, (level) => level < -90, "the level of silence");
  await b.click("#end");
  await until(a, "over");
  assert.equal(volume(), 0, "someone who wants silence keeps it");
});

// As on the phone of someone who never wants to hear films in the bus.
test("a pasted link opens the call too, and it doesn't start in silence", async () => {
  await b.click("#over-second");
  await b.waitForSelector("[data-do=paste]:visible");
  await b.evaluate((link) => window.tailzapApp.copy(link), `Here: ${link}`);
  await b.click("[data-do=paste]:visible");
  await b.click("#paste-clip");
  await until(b, "join");
  await a.click("#over-first");
  await b.click("[data-do=join]");
  await together();
  await eventually(volume, (volume) => volume >= 6, "the volume");
  await eventually(loudness, (level) => level > -75, "the loudspeaker's level");
});

test("a picture of the call is with the other pictures of the phone", async () => {
  await b.click("#shot");
  await b.locator("#words .tells", { hasText: "Picture saved in your gallery" }).waitFor({ timeout: 30_000 });
  const pictures = shell("content query --uri content://media/external/images/media --projection _display_name:relative_path");
  assert.match(pictures, /_display_name=tailzap 20[\d. -]+\.jpg, relative_path=Pictures\/tailzap\//);
});

test("the call uses the whole screen, and the app's back key ends that first", async () => {
  /** The page as wide, or as high, as it should be, and how much room it leaves for the clock at the top. */
  const looks = (wide) =>
    b.waitForFunction((wide) => {
      const room = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--bar-top"));
      return wide ? innerWidth > 1.5 * innerHeight && room === 0 : innerHeight > 1.5 * innerWidth && room > 10;
    }, wide);
  await looks(false);
  await b.click("#full");
  await b.waitForFunction(() => document.body.dataset.full === "yes");
  // The picture from a computer is wide, so the phone turns it.
  await looks(true);
  pressKey("BACK");
  await b.waitForFunction(() => document.body.dataset.full === "no");
  await looks(false);
  assert.equal(await b.evaluate(() => document.body.dataset.stage), "call", "the call goes on");
});

test("the volume is as before, and someone in the app can start a call too", async () => {
  await b.click("#end");
  await until(a, "over");
  await a.context().close();
  await eventually(volume, (volume) => volume === 0, "the volume after the call");
  await b.click("#over-second");
  await b.click("[data-do=start]:visible");
  // Someone who has only ever joined calls doesn't know yet how direct connections work.
  await b.waitForFunction(() => document.querySelector("#direct").open || document.body.dataset.stage === "invite");
  if (await b.isVisible("#direct")) await b.click("[data-do=direct-ok]");
  await b.waitForFunction((old) => /#./.test(document.querySelector("#link").value) && document.querySelector("#link").value !== old, link);
  link = await b.inputValue("#link");
  a = await person(browser, link.replace(HERE, `localhost:${PORT}`), { before: spy });
  await a.click("[data-do=join]");
  await together();
});
