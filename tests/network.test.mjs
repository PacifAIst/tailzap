// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// Calls between two real networks, each behind its own router. Needs Linux, root and coturn.
import assert from "node:assert/strict";
import { after, afterEach, before, describe, test } from "node:test";
import { launch, person, stage, until } from "./browser.mjs";
import { build, ORIGIN, possible, STUN, TURN } from "./lab.mjs";

const spy = () => {
  window.calls = [];
  const Call = window.RTCPeerConnection;
  window.RTCPeerConnection = class extends Call {
    constructor(...options) {
      super(...options);
      window.calls.push(this);
    }
  };
};
const frames = (page) =>
  page.evaluate(() => document.querySelector("#them").getVideoPlaybackQuality().totalVideoFrames);

/** Where the call goes: the own address and the other one, as this side sees them. */
const way = (page) =>
  page.evaluate(async () => {
    const stats = await window.calls.at(-1).getStats();
    const transport = [...stats.values()].find((entry) => entry.type === "transport");
    const pair = stats.get(transport.selectedCandidatePairId);
    const end = ({ candidateType, address }) => `${candidateType} ${address}`;
    return [end(stats.get(pair.localCandidateId)), end(stats.get(pair.remoteCandidateId))];
  });

/** Every address that this side has learned about the other person. */
const learned = (page) =>
  page.evaluate(async () => {
    const stats = [...(await window.calls.at(-1).getStats()).values()];
    return stats.filter((entry) => entry.type === "remote-candidate").map((entry) => entry.address);
  });

/** Waits until new frames arrive on both sides, and returns how many seconds that took. */
async function picture(pages, patience = 45) {
  const start = Date.now();
  let [last, steady] = [await Promise.all(pages.map(frames)), 0];
  while (steady < 4) {
    assert.ok(Date.now() - start < patience * 1_000, "the picture did not come back");
    await pages[0].waitForTimeout(250);
    const now = await Promise.all(pages.map(frames));
    steady = now.every((count, at) => count > last[at]) ? steady + 1 : 0;
    last = now;
  }
  return (Date.now() - start) / 1_000;
}

async function settle(page, { stun = STUN, turn, user = TURN.user, password = TURN.password, relay } = {}) {
  await page.click(".top [data-do=settings]");
  await page.fill("#stun", stun);
  if (turn) {
    await page.fill("#turn", turn);
    await page.fill("#turn-user", user);
    await page.fill("#turn-pass", password);
  }
  if (relay) await page.click("#relay");
  await page.click("[data-do=settings-save]");
}

for (const strict of [false, true]) {
  describe(strict ? "with strict routers" : "with ordinary routers", { skip: !possible() }, () => {
    let lab, homes, pages;
    before(async () => {
      lab = await build({ strict });
      homes = await Promise.all(["a", "b"].map((home) => {
        const { args, executablePath } = lab.browser(home);
        return launch(args, executablePath);
      }));
    });
    afterEach(() => Promise.all((pages ?? []).map((page) => page.context().close())));
    after(async () => {
      await Promise.all(homes.map((home) => home.close()));
      lab.stop();
    });

    async function ring(ofA = {}, ofB = {}) {
      const a = await person(homes[0], ORIGIN, { before: spy });
      pages = [a];
      await settle(a, ofA);
      await a.click("[data-do=start]");
      await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
      const b = await person(homes[1], await a.inputValue("#link"), { before: spy });
      pages.push(b);
      await settle(b, ofB);
      await b.click("[data-do=join]");
      return [a, b];
    }
    const call = async (...options) => {
      const [a, b] = await ring(...options);
      await Promise.all([until(a, "call"), until(b, "call")]);
      await picture([a, b]);
      return [a, b];
    };

    if (strict) {
      test("a direct call is impossible, and the page says so", async () => {
        const [a, b] = await ring();
        await Promise.all([until(a, "over", 45_000), until(b, "over", 45_000)]);
        assert.equal(await a.textContent("#over-title"), "Your networks don’t let you connect.");
      });

      test("a TURN server on one side is enough", async () => {
        const [a, b] = await call({ turn: TURN.address });
        const [own] = await way(a);
        assert.match(own, /203\.0\.113\.10/, "the call goes through the TURN server");
        await a.click("[data-do=safety]");
        await a.waitForFunction(() => document.querySelector("#route").textContent.includes("TURN"));
        assert.equal(await stage(b), "call");
      });
      return;
    }

    test("two homes find each other directly", async () => {
      const [a, b] = await call();
      assert.deepEqual(await way(a), ["srflx 203.0.113.21", "srflx 203.0.113.31"]);
      assert.deepEqual(await way(b), ["srflx 203.0.113.31", "srflx 203.0.113.21"]);
    });

    test("relay only hides the own address", async () => {
      const [a, b] = await call({ turn: TURN.address, relay: true });
      const addresses = await learned(b);
      assert.ok(addresses.length > 0 && addresses.every((address) => address === "203.0.113.10"), String(addresses));
      assert.match((await way(a))[0], /^relay/);
    });

    test("the TURN test tells what is wrong", async () => {
      const a = await person(homes[0], ORIGIN);
      pages = [a];
      for (const [turn, password, answer] of [
        [TURN.address, TURN.password, "Works."],
        [TURN.address, "wrong", "Wrong username or password."],
        ["turn:203.0.113.99:3478?transport=udp", TURN.password, "No answer from this server."],
      ]) {
        await a.click(".top [data-do=settings]");
        await a.fill("#turn", turn);
        await a.fill("#turn-user", TURN.user);
        await a.fill("#turn-pass", password);
        await a.click("[data-do=test]");
        await a.waitForFunction((answer) => document.querySelector("#test-result").textContent === answer, answer, { timeout: 8_000 });
        await a.click("#settings [data-do=close]");
      }
    });

    test("a call survives an unplugged router", async () => {
      const [a, b] = await call();
      const code = await a.textContent("#code");
      lab.cable("home2", "down");
      await a.waitForTimeout(9_000);
      assert.equal(await a.textContent("#call-note"), "Looking for a new way");
      lab.cable("home2", "up");
      const seconds = await picture([a, b]);
      console.log(`# back ${seconds.toFixed(1)} s after the cable`);
      assert.deepEqual([await a.textContent("#code"), await b.textContent("#code")], [code, code]);
    });

    // This one comes last, because the Wi-Fi stays off.
    test("a call moves from Wi-Fi to mobile data", async () => {
      const [a, b] = await call();
      const code = await a.textContent("#code");
      lab.leaveWifi();
      const seconds = await picture([a, b]);
      console.log(`# back ${seconds.toFixed(1)} s after leaving the Wi-Fi`);
      assert.deepEqual(await way(a), ["srflx 203.0.113.22", "srflx 203.0.113.31"]);
      assert.deepEqual([await a.textContent("#code"), await b.textContent("#code")], [code, code]);
      await a.waitForFunction(() => document.querySelector("#call-note").textContent === "", null, { timeout: 5_000 });
    });
  });
}
