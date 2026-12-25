// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// What the other person hears: changed voices, and packets that tell nothing.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { serve } from "./server.mjs";
import { flowing, launch, meet, person, spy, until } from "./browser.mjs";

const [HIGH, DEEP, ROBOT, ECHO] = [0, 1, 2, 3];
/** The pitch of the made-up voice. */
const PITCH = 180;

let server, browser;
before(async () => {
  server = await serve({ page: true });
  browser = await launch();
});
after(async () => {
  await browser.close();
  await server.stop();
});
const close = (...pages) => Promise.all(pages.map((page) => page.context().close()));
const plain = (link) => person(browser, link ?? server.url, { before: spy });

/** A microphone that hears someone say "aah", half a second on and half a second off. */
const singer = `(${spy})(); (${(pitch) => {
  const ask = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
  navigator.mediaDevices.getUserMedia = async (wish) => {
    const stream = await ask(wish);
    if (!wish.audio) return stream;
    for (const track of stream.getAudioTracks()) stream.removeTrack(track);
    const room = new AudioContext();
    const mouth = new OscillatorNode(room, { type: "sawtooth", frequency: pitch });
    const throat = new BiquadFilterNode(room, { type: "lowpass", frequency: 1_500 });
    const breath = new GainNode(room, { gain: 0 });
    const out = new MediaStreamAudioDestinationNode(room);
    mouth.connect(throat).connect(breath).connect(out);
    mouth.start();
    for (let time = 0; time < 300; time += 1) {
      breath.gain.setTargetAtTime(window.whisper ? 0 : 0.35, room.currentTime + time, 0.01);
      breath.gain.setTargetAtTime(0, room.currentTime + time + 0.5, 0.01);
    }
    // Loud and quiet, for the test of the packets.
    window.breath = breath;
    stream.addTrack(out.stream.getAudioTracks()[0]);
    return stream;
  };
}})(${PITCH});`;

/** Listens for a while. Returns the pitch of the loud moments, and how loud the quiet ones are. */
const listen = (page) =>
  page.evaluate(async () => {
    const room = (window.room ??= new AudioContext());
    const ear = new AnalyserNode(room, { fftSize: 4_096 });
    const source = room.createMediaStreamSource(document.querySelector("#them").srcObject);
    source.connect(ear);
    const wave = new Float32Array(ear.fftSize);
    const all = [];
    for (let look = 0; look < 60; look++) {
      await new Promise((done) => setTimeout(done, 50));
      ear.getFloatTimeDomainData(wave);
      const loud = Math.sqrt(wave.reduce((sum, value) => sum + value * value, 0) / wave.length);
      // The shift with which the sound looks most like itself.
      let [best, like] = [0, 0];
      const most = Math.round(room.sampleRate / 70);
      const scores = [];
      for (let shift = Math.round(room.sampleRate / 420); shift < most; shift++) {
        let [both, one, two] = [0, 0, 0];
        for (let at = 0; at + most < wave.length; at += 2) {
          both += wave[at] * wave[at + shift];
          one += wave[at] ** 2;
          two += wave[at + shift] ** 2;
        }
        const score = both / Math.sqrt(one * two + 1e-12);
        scores.push([shift, score]);
        if (score > like) [best, like] = [shift, score];
      }
      // The shortest one that is almost as good, because two waves look like each other too.
      const first = scores.find(([, score], at) => score > like * 0.93 && score >= (scores[at + 1]?.[1] ?? 0));
      all.push({ loud, pitch: room.sampleRate / (first?.[0] ?? best), like });
    }
    source.disconnect();
    all.sort((one, two) => two.loud - one.loud);
    const sung = all.slice(0, 15).map(({ pitch }) => pitch).sort((one, two) => one - two);
    return { pitch: sung[7], loud: all[7].loud, quiet: all.at(-8).loud };
  });

const near = (value, wish, what) => assert.ok(Math.abs(value / wish - 1) < 0.07, `${what}: ${value.toFixed(0)} instead of ${wish.toFixed(0)}`);

test("four voices, and the own one again", async () => {
  const a = await person(browser, server.url, { before: singer });
  const { b } = await meet(a, plain);
  await flowing(b);
  const own = await listen(b);
  near(own.pitch, PITCH, "the own voice");
  assert.ok(own.quiet < own.loud / 8, `it stops between: ${JSON.stringify(own)}`);

  await a.click("#voice");
  const choose = async (voice) => {
    await a.click(`#voice-${voice}`);
    await a.waitForFunction(() => !document.querySelector("#voices-note").textContent.startsWith("Loading"));
    assert.equal(await a.getAttribute(`#voice-${voice}`, "aria-pressed"), "true");
    await a.waitForTimeout(1_200);
    return listen(b);
  };
  near((await choose(HIGH)).pitch, PITCH * 1.58, "high");
  near((await choose(DEEP)).pitch, PITCH * 0.7, "deep");
  near((await choose(ROBOT)).pitch, 100, "a robot");
  const echo = await choose(ECHO);
  near(echo.pitch, PITCH, "an echo");
  assert.ok(echo.quiet > echo.loud / 12, `it goes on between: ${JSON.stringify(echo)}`);
  await a.click("#own-voice");
  await a.waitForTimeout(1_200);
  const again = await listen(b);
  near(again.pitch, PITCH, "the own voice again");
  assert.ok(again.quiet < again.loud / 8);
  assert.equal(await a.locator("#voices [aria-pressed=true]").count(), 0);
  assert.deepEqual([...a.problems, ...b.problems], []);
  await close(a, b);
});

test("a voice stays for the next call, and muting still works", async () => {
  const a = await person(browser, server.url, { before: singer });
  const { b } = await meet(a, plain);
  await a.click("#voice");
  await a.click(`#voice-${DEEP}`);
  await a.waitForTimeout(1_500);
  near((await listen(b)).pitch, PITCH * 0.7, "deep");
  await a.click("#mic");
  await a.waitForTimeout(1_000);
  assert.ok((await listen(b)).loud < 0.002, "nobody hears a muted voice");
  await a.click("#mic");
  await b.click("#end");
  await Promise.all([until(a, "over"), until(b, "over")]);
  await b.click("#over-first");
  await a.click("#over-first");
  await Promise.all([until(a, "call"), until(b, "call")]);
  await a.waitForTimeout(1_500);
  near((await listen(b)).pitch, PITCH * 0.7, "deep in the next call");
  await close(a, b);
});

test("a browser that can't change voices says so, and the call goes on", async () => {
  const a = await person(browser, server.url, { before: singer });
  await a.route("**/tz_voice_bg.wasm", (route) => route.abort());
  const { b } = await meet(a, plain);
  await a.click("#voice");
  await a.click(`#voice-${ROBOT}`);
  await a.waitForFunction(() => document.querySelector("#voices-note").textContent === "This browser can’t change voices.");
  assert.equal(await a.getAttribute(`#voice-${ROBOT}`, "aria-pressed"), "false");
  near((await listen(b)).pitch, PITCH, "the own voice");
  await flowing(b);
  await close(a, b);
});

test("all sound packets have the same size, loud or quiet", async () => {
  const a = await person(browser, server.url, { before: singer });
  const { b } = await meet(a, plain);
  await flowing(b);
  const sizes = (page) =>
    page.evaluate(async () => {
      const call = window.seen.calls.at(-1);
      const look = async () => {
        const stats = [...(await call.getStats()).values()];
        const { packetsSent, bytesSent, headerBytesSent } = stats.find((entry) => entry.type === "outbound-rtp" && entry.kind === "audio");
        return [packetsSent, bytesSent, headerBytesSent];
      };
      const sizes = new Set();
      let last = await look();
      // Often enough that loud and quiet moments fall apart.
      for (let time = 0; time < 40; time++) {
        await new Promise((done) => setTimeout(done, 90));
        const now = await look();
        const [packets, bytes] = now.map((value, at) => value - last[at]);
        if (packets > 0) sizes.add(bytes / packets);
        last = now;
      }
      return [...sizes];
    });
  const [ofA, ofB] = await Promise.all([sizes(a), sizes(b)]);
  assert.equal(ofA.length, 1, `sizes from the first side: ${ofA}`);
  assert.equal(ofB.length, 1, `sizes from the second side: ${ofB}`);
  await a.click("#lock");
  await a.waitForFunction(() => document.querySelector("#steady").textContent.startsWith("All packets have the same size"));
  // Nothing outside of the encryption says how loud it is either.
  const talks = await a.evaluate(() => {
    const call = window.seen.calls.at(-1);
    return [call.localDescription.sdp, call.remoteDescription.sdp].map((text) => text.includes("ssrc-audio-level"));
  });
  assert.equal(talks[1], false, "this side doesn't send it");
  await close(a, b);
});
