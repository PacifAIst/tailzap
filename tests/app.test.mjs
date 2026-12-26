// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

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
import { flowing, holds, launch, person, spy, until } from "./browser.mjs";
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
  let [output, speaker, listening] = [false, false, false];
  const levels = [-200];
  for (const line of shell("dumpsys media.audio_flinger").split("\n")) {
    // The microphone has the same kind of list, and it mentions the loudspeaker too.
    const [, way] = line.match(/^[-\s]*(Output|Input) thread/) ?? [];
    if (way) [output, speaker, listening] = [way === "Output", false, false];
    if (/Output devices?:/.test(line)) speaker = output && /OUT_SPEAKER/.test(line);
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

/** The page inside the app that runs now. The one of an app that has just ended stays in the list for a moment. */
async function inside() {
  const [phone] = await android.devices({ omitDriverInstall: true });
  const own = () => {
    const app = Number(shell(`pidof ${PACKAGE} || true`));
    return phone.webViews().find((view) => view.pkg() === PACKAGE && view.pid() === app);
  };
  return (await eventually(own, Boolean, "the page in the app", 60)).page();
}

/** Waits until the keys of the phone go to this window. */
const inFront = (name) =>
  eventually(() => shell("dumpsys window | grep mCurrentFocus || true"), (windows) => name.test(windows), "what is in front", 40);

let server, browser, a, b, link, code;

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
  // What the app itself says is in the language of its page, and so is the note about the call.
  await b.click("#speak-ja");
  await b.click("[data-do=start]:visible");
  await eventually(() => shell("dumpsys notification --noredact"), (notes) => notes.includes("相手を待っています"), "the notes");
  await b.waitForFunction((old) => /#./.test(document.querySelector("#link").value) && document.querySelector("#link").value !== old, link);
  link = await b.inputValue("#link");
  a = await person(browser, link.replace(HERE, `localhost:${PORT}`), { before: spy });
  await a.click("[data-do=join]");
  await together();
  await b.click("#end");
  await until(a, "over");
  await b.click("#over-second");
  await b.click("#speak-en");
});

test("the picture of a QR code goes to the app that the person chooses, and to no other", async () => {
  await b.click("[data-do=start]:visible");
  await until(b, "invite");
  await b.click("[data-do=qr-copy]");
  await b.waitForFunction(() => document.querySelector("#qr-copy").textContent === "Copied", null, { timeout: 30_000 });
  await b.click("[data-do=qr-share]");
  // Android's list of apps lies in front of ours, until the back key.
  await inFront(/Chooser|Resolver/i);
  await new Promise((done) => setTimeout(done, 1_000));
  pressKey("BACK");
  await inFront(/tailzap/);
  const [name, ...others] = shell(`run-as ${PACKAGE} ls cache/shelf`).trim().split(/\s+/);
  assert.match(name, /^tailzap-[0-9a-f]+\.png$/);
  assert.deepEqual(others, [], "only the last one is kept");
  const picture = adb("exec-out", `run-as ${PACKAGE} cat cache/shelf/${name}`);
  // Any other app that knows the address of the picture still can't read it.
  let answer;
  try {
    answer = execFileSync("adb", ["shell", `content read --uri content://${PACKAGE}.shelf/${name} 2>&1`]).toString("latin1");
  } catch (error) {
    answer = `${error.stdout}${error.stderr}`;
  }
  assert.ok(!answer.includes("PNG"), "a stranger has read it");
  assert.match(answer, /Permission Denial|SecurityException/);
  // It is the code of this call. The browser can't go where it leads, but tries.
  a = await person(browser, `https://localhost:${PORT}/`, { before: spy });
  await a.route((address) => address.host === HERE, (route) => route.fulfill({ contentType: "text/html", body: "here" }));
  await a.click("#home [data-do=scan]");
  await a.setInputFiles("#scan-file", { name, mimeType: "image/png", buffer: picture });
  await a.waitForURL((address) => address.host === HERE);
  assert.equal(a.url(), await b.inputValue("#link"));
  await a.context().close();
  await b.click("[data-do=leave]");
  code = picture.toString("base64");
});

test("the app scans QR codes, and only asks for the camera", async () => {
  // Android ends an app when it takes something away from it.
  for (const permission of ["CAMERA", "RECORD_AUDIO"]) shell(`pm revoke ${PACKAGE} android.permission.${permission}`);
  shell(`am start -W -n ${PACKAGE}/.MainActivity`);
  b = await inside();
  await until(b, "home", 60_000);
  await b.click("[data-do=scan]:visible");
  /** The buttons of Android's question, with their names and places. */
  const question = () => shell("rm -f /sdcard/window.xml; uiautomator dump /sdcard/window.xml > /dev/null 2>&1; cat /sdcard/window.xml 2> /dev/null || true");
  const seen = await eventually(question, (window) => /permission_allow_foreground_only_button/.test(window), "Android's question", 60);
  assert.match(seen, /take pictures/i);
  assert.doesNotMatch(seen, /record audio/i);
  const [, left, top, right, bottom] = seen.match(/permission_allow_foreground_only_button[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/).map(Number);
  shell(`input tap ${(left + right) / 2} ${(top + bottom) / 2}`);
  await b.waitForFunction(() => document.querySelector("#scan-view").videoWidth > 0, null, { timeout: 30_000 });
  assert.match(shell(`dumpsys package ${PACKAGE}`), /android\.permission\.RECORD_AUDIO: granted=false/);
  await b.click("#scan [data-do=close]");
  await b.waitForFunction(() => document.querySelector("#scan-view").srcObject === null);
  // The emulated camera sees nothing but a pattern, so the page holds the code in front of it.
  await b.addInitScript(holds);
  await b.reload();
  await until(b, "home", 60_000);
  await b.click("[data-do=scan]:visible");
  await b.waitForFunction(() => document.querySelector("#scan-view").videoWidth > 0, null, { timeout: 30_000 });
  await b.evaluate((code) => window.hold(code), code);
  await until(b, "join", 60_000);
});
