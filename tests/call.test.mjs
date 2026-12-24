// Whole calls between two browser windows, with the real handshake server in between.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";
import { serve } from "./server.mjs";
import { arrived, as, flowing, launch, meet, person, spy, stage, until } from "./browser.mjs";

/** What the server gets when it asks YouTube. */
const asked = [];
const youtube = async (request) => {
  asked.push([request.url, [...request.headers.keys()].sort().join(" ")]);
  const { hostname, pathname, searchParams } = new URL(request.url);
  if (hostname === "i.ytimg.com" && pathname === "/vi/aBcDeFgHi_1/hqdefault.jpg") {
    return new Response(readFileSync(new URL("media/thumbnail.jpg", import.meta.url)), { headers: { "content-type": "image/jpeg" } });
  }
  if (hostname === "www.youtube.com" && pathname === "/oembed" && searchParams.get("url").endsWith("=aBcDeFgHi_1")) {
    return Response.json({ title: "Gatos <b>y más</b> ⚡", author_name: "tailzap" });
  }
  return new Response("Not Found", { status: 404 });
};

let server, browser;
before(async () => {
  server = await serve({ page: true, outside: youtube });
  browser = await launch();
});
after(async () => {
  await browser.close();
  await server.stop();
});

const open = (link, before = spy, more = {}) => person(browser, link ?? server.url, { before, ...more });
const close = (...pages) => Promise.all(pages.map((page) => page.context().close()));

test("two people see and hear each other, and can check that nobody is in between", async () => {
  const a = await open();
  const { b, link } = await meet(a, open);
  await flowing(a, b);
  assert.equal((await arrived(a)).codec, "video/VP9");
  const [one, two] = await Promise.all([a.textContent("#code"), b.textContent("#code")]);
  assert.match(one, /^\d{3} \d{3}$/);
  assert.equal(one, two);
  const secret = link.split("#")[1];
  for (const page of [a, b]) {
    assert.ok(!page.url().includes(secret), "the secret is not in the address bar");
    const sent = await page.evaluate(() => window.seen.sent.join("\n"));
    for (const word of ["candidate", "fingerprint", "ice-pwd", secret]) {
      assert.ok(!sent.includes(word), `the server could read "${word}"`);
    }
    assert.deepEqual(page.problems, []);
  }
  await a.click("[data-do=safety]");
  await a.waitForFunction(() => document.querySelector("#route").textContent.includes("Direct"));
  // The browser's own encryption, below ours.
  const version = Number(browser.version().split(".")[0]);
  assert.match(await a.textContent("#dtls"), version < 149 ? /^DTLS 1\.[23]$/ : /^DTLS 1\.3$/);
  await close(a, b);
});

test("someone compares the digits, and nobody has to do it twice", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  assert.equal(await a.textContent("#compare-code"), await b.textContent("#compare-code"));
  assert.equal(await a.textContent("#compare-code"), await a.textContent("#code"));
  await a.click("[data-do=same]");
  assert.equal(await a.isVisible("#compare"), false);
  assert.equal(await a.textContent("#lock-word"), "Locked and checked");
  assert.equal(await b.textContent("#lock-word"), "Locked");
  // The other one sees other digits.
  await b.click("[data-do=different]");
  await Promise.all([until(a, "over"), until(b, "over")]);
  assert.equal(await b.textContent("#over-title"), "Good that you checked.");
  assert.equal(await a.textContent("#over-title"), "They hung up.");
  await close(a, b);
});

test("messages arrive, and leave the browser sealed", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await a.click("#chat-open");
  await a.fill("#say-text", "  meow <b>meow</b> 猫 https://example.org/a?b=1 ");
  await a.press("#say-text", "Enter");
  await b.waitForSelector("#words li");
  const text = "meow <b>meow</b> 猫 https://example.org/a?b=1";
  assert.equal(await b.textContent("#words li"), text);
  assert.equal(await a.textContent("#talk li.mine"), text);
  assert.equal(await b.textContent("#unread"), "1");
  await b.click("#chat-open");
  assert.equal(await b.isVisible("#unread"), false);
  assert.equal(await b.textContent("#talk li:last-child"), text);
  const link = b.locator("#talk li:last-child a");
  assert.equal(await link.getAttribute("href"), "https://example.org/a?b=1");
  assert.equal(await link.getAttribute("rel"), "noopener noreferrer");
  const sent = await a.evaluate(() => window.seen.sent.join("\n"));
  assert.ok(!sent.includes("meow"), "the message was sent in the clear");
  await close(a, b);
});

test("emoji go where the cursor is", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await a.click("#chat-open");
  await a.click("#emoji-open");
  assert.ok((await a.locator("#emoji button").count()) > 140);
  await a.fill("#say-text", "ab");
  await a.evaluate(() => document.querySelector("#say-text").setSelectionRange(1, 1));
  await a.click("[data-do='put-😂']");
  await a.click("[data-do='put-🫒']");
  assert.equal(await a.inputValue("#say-text"), "a😂🫒b");
  // Someone who touches the line decides where the next one goes.
  await a.focus("#say-text");
  await a.evaluate(() => document.querySelector("#say-text").setSelectionRange(0, 0));
  await a.click("[data-do='put-🔥']");
  assert.equal(await a.inputValue("#say-text"), "🔥a😂🫒b");
  await a.fill("#say-text", "a😂🫒b");
  await a.click("#say [type=submit]");
  await b.waitForSelector("#words li");
  assert.equal(await b.textContent("#words li"), "a😂🫒b");
  // A few emoji alone are shown large.
  await a.fill("#say-text", "❤️🔥");
  await a.press("#say-text", "Enter");
  await b.waitForSelector("#words li.large");
  await close(a, b);
});

test("a zap shakes the other screen, once every 8 seconds", async () => {
  const quick = `window.skip = 0; const clock = performance.now.bind(performance); performance.now = () => clock() + window.skip;`;
  const buzz = `window.buzzes = 0; Navigator.prototype.vibrate = () => (window.buzzes += 1, true);`;
  const a = await open(undefined, `(${spy})(); ${quick}`);
  const { b } = await meet(a, (link) => open(link, `(${spy})(); ${buzz}`));
  const struck = () => b.evaluate(() => [document.body.dataset.struck ?? "", window.buzzes, window.seen.notes]);
  assert.deepEqual(await struck(), ["", 0, 0]);
  await a.click("#zap");
  await b.waitForFunction(() => window.buzzes === 1);
  const [turn, , notes] = await struck();
  assert.equal(turn, "1");
  assert.ok(notes > 0, "it can be heard");
  assert.equal(await b.evaluate(() => getComputedStyle(document.querySelector(".frame")).animationName), "shake-a");
  assert.match(await b.textContent("#talk"), /They zapped you/);
  // Not again before it is charged.
  assert.equal(await a.getAttribute("#zap", "aria-disabled"), "true");
  await a.click("#zap", { force: true });
  await a.waitForTimeout(500);
  assert.equal((await struck())[1], 1);
  // Someone who plays with the clock doesn't get more zaps through.
  await a.evaluate(() => (window.skip = 9_000));
  await a.click("#zap", { force: true });
  await a.waitForTimeout(500);
  assert.equal((await struck())[1], 1, "the other side counts too");
  await a.waitForSelector("#zap:not([aria-disabled])", { timeout: 9_500 });
  await a.evaluate(() => (window.skip = 20_000));
  await a.click("#zap");
  await b.waitForFunction(() => window.buzzes === 2);
  assert.equal((await struck())[0], "0", "the movement starts again");
  await flowing(a, b);
  await close(a, b);
});

test("a zap reaches someone who looks at another page", async () => {
  const away = `Object.defineProperty(Document.prototype, "hidden", { get: () => window.away === true });`;
  const a = await open();
  const { b } = await meet(a, (link) => open(link, `(${spy})(); ${away}`));
  await b.evaluate(() => (window.away = true));
  await a.click("#zap");
  await b.waitForFunction(() => document.title.includes("ZAP"));
  await b.evaluate(() => (window.away = false));
  await b.waitForFunction(() => document.title === "tailzap: video calls for two");
  await close(a, b);
});

test("on a device that asks for less movement, a zap is only a nudge", async () => {
  const a = await open();
  const { b } = await meet(a, (link) => open(link, spy, { calm: true }));
  await a.click("#zap");
  await b.waitForFunction(() => document.body.dataset.struck === "1");
  assert.match(await b.evaluate(() => getComputedStyle(document.querySelector(".frame")).animationName), /^nudge/);
  await close(a, b);
});

test("a call without video never touches the camera", async () => {
  const a = await open();
  await a.click("[data-do=start-dark]");
  await a.click("[data-do=direct-ok]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  const b = await open(await a.inputValue("#link"));
  await b.click("[data-do=join-dark]");
  await Promise.all([until(a, "call"), until(b, "call")]);
  for (const page of [a, b]) {
    await page.waitForSelector("#them-dark .logo", { state: "visible" });
    assert.deepEqual(await page.evaluate(() => window.seen.asked), ["audio"]);
    assert.equal(await page.getAttribute("#camera", "aria-pressed"), "true");
  }
  // The tail shines when they speak.
  await b.waitForFunction(() => Number(document.querySelector("#them-dark").style.getPropertyValue("--loud")) > 0.02);
  // Loading the page again doesn't switch the camera on either.
  a.on("dialog", (question) => question.accept());
  await a.reload();
  await until(a, "invite");
  await a.waitForFunction(() => window.seen.asked.length > 0);
  assert.deepEqual(await a.evaluate(() => window.seen.asked), ["audio"]);
  await until(b, "over", 20_000);
  await b.click("#over-first");
  await Promise.all([until(a, "call"), until(b, "call")]);
  // It goes on when someone wants it.
  await a.click("#camera");
  await b.waitForSelector("#them-dark", { state: "hidden" });
  await flowing(b);
  assert.deepEqual(await a.evaluate(() => window.seen.asked), ["audio", "video"]);
  assert.deepEqual([...a.problems, ...b.problems], []);
  await close(a, b);
});

test("the donation button is on every page", async () => {
  const a = await open();
  const link = "https://whydonate.com/fundraising/support-100-free-open-source-github-repositories";
  const shown = async () => {
    const button = a.locator(".donate:visible").first();
    return [await button.getAttribute("href"), await button.getAttribute("target"), await button.getAttribute("rel")];
  };
  assert.deepEqual(await shown(), [link, "_blank", "noopener noreferrer"]);
  await a.click("#home [data-do=about]");
  assert.equal(await a.locator("#about .donate").getAttribute("href"), link);
  await a.click("#about [data-do=close]");
  const { b } = await meet(a, open);
  await a.click("#end");
  await until(a, "over");
  assert.deepEqual(await shown(), [link, "_blank", "noopener noreferrer"]);
  await close(a, b);
});

/** A small copy of a canvas, as numbers. */
const picture = (page, id) =>
  page.evaluate((id) => {
    const from = document.querySelector(id);
    const copy = Object.assign(document.createElement("canvas"), { width: 60, height: 120 });
    const pen = copy.getContext("2d");
    return new Promise((done) =>
      requestAnimationFrame(() => {
        pen.drawImage(from, 0, 0, 60, 120);
        done([...pen.getImageData(0, 0, 60, 120).data]);
      }),
    );
  }, id);

/** How many of its points are not empty. */
const painted = async (page, id) => (await picture(page, id)).filter((value, at) => at % 4 === 3 && value > 0).length;

/** Opens the tray and picks a splash. */
async function splash(page, number) {
  await page.click("#splash");
  await page.click(`#splash-${number}`);
}

test("splashes appear on both sides, move, and are gone after two seconds", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await a.click("#splash");
  await a.waitForTimeout(3_000);
  for (let number = 0; number < 8; number++) {
    assert.ok((await painted(a, `#splash-${number} canvas`)) > 300, `button ${number} has a picture`);
  }
  await a.click("#splash");
  for (let number = 0; number < 8; number++) {
    await splash(a, number);
    assert.equal(await a.isVisible("#tray"), false, "nothing stands in front of it");
    const start = Date.now();
    const seen = [[], []];
    while (Date.now() - start < 1_500) {
      const now = await Promise.all([picture(a, "#fx"), picture(b, "#fx")]);
      now.forEach((one, at) => seen[at].push(one));
      await a.waitForTimeout(120);
    }
    for (const pictures of seen) {
      const most = Math.max(...pictures.map((one) => one.filter((value, at) => at % 4 === 3 && value > 0).length));
      assert.ok(most > 200, `splash ${number} painted ${most}`);
      const different = new Set(pictures.map((one) => one.join())).size;
      assert.ok(different > pictures.length / 2, `splash ${number} has only ${different} different pictures of ${pictures.length}`);
    }
    await a.waitForTimeout(Math.max(0, start + 2_400 - Date.now()));
    assert.deepEqual(await Promise.all([painted(a, "#fx"), painted(b, "#fx")]), [0, 0], `splash ${number} is still there`);
  }
  await a.mouse.dblclick(60, 420);
  await b.waitForTimeout(600);
  assert.ok((await painted(b, "#fx")) > 200, "a double tap sends hearts");
  await close(a, b);
});

test("splashes make a sound, until someone doesn't want them to", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  const notes = (page) => page.evaluate(() => window.seen.notes);
  await splash(a, 1);
  await b.waitForFunction(() => window.seen.notes === 6);
  assert.equal(await notes(a), 6, "six claps");
  await b.click("#splash");
  await b.click("#hush");
  assert.equal(await b.getAttribute("#hush", "aria-label"), "Turn sounds on");
  await a.waitForTimeout(400);
  await splash(a, 7);
  await b.waitForTimeout(600);
  assert.deepEqual([await notes(a), await notes(b)], [10, 6], "silent on one side only");
  // The next call remembers it.
  assert.equal(await b.evaluate(() => localStorage.getItem("tailzap.quiet")), "1");
  await close(a, b);
});

test("fifty splashes in a row don't stop the picture", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await a.click("#splash");
  await a.waitForTimeout(3_000);
  const frozen = () =>
    b.evaluate(async () => {
      const stats = [...(await window.seen.calls.at(-1).getStats()).values()];
      return stats.find((entry) => entry.type === "inbound-rtp" && entry.kind === "video").totalFreezesDuration;
    });
  const [before, start] = [await frozen(), Date.now()];
  let most = 0;
  for (let count = 0; count < 50; count++) {
    await a.evaluate((number) => document.querySelector(`#splash-${number}`).click(), count % 8);
    await a.waitForTimeout(310);
    if (count % 5 === 0) most = Math.max(most, await painted(b, "#fx"));
  }
  assert.ok(most > 200, "they were seen");
  // A busy computer may stumble, but the picture has to go on.
  const share = (1_000 * ((await frozen()) - before)) / (Date.now() - start);
  assert.ok(share < 0.1, `the picture stood still for ${Math.round(100 * share)}% of the time`);
  await a.waitForTimeout(3_000);
  assert.equal(await painted(b, "#fx"), 0);
  await flowing(a, b);
  await close(a, b);
});

test("someone who likes less motion gets still pictures, and they are gone after two seconds too", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await b.click("#splash");
  await b.click("#calm");
  assert.equal(await b.getAttribute("#calm", "aria-pressed"), "true");
  await b.click("#splash");
  await a.waitForTimeout(3_000);
  await splash(a, 3);
  await b.waitForTimeout(700);
  const looks = async () => Promise.all([a, b].map((page) => picture(page, "#fx")));
  const [first, second] = [await looks(), await looks()];
  assert.ok(first[1].some((value) => value > 0), "the star is there");
  assert.deepEqual(first[1], second[1], "it stands still");
  assert.notDeepEqual(first[0], second[0], "for the other person it moves");
  await b.waitForTimeout(1_800);
  assert.deepEqual(await Promise.all([painted(a, "#fx"), painted(b, "#fx")]), [0, 0], "nothing stays behind");
  // A zap doesn't shake them, and the next call remembers it.
  await a.click("#zap");
  await b.waitForFunction(() => document.body.dataset.struck === "1");
  assert.equal(await b.evaluate(() => getComputedStyle(document.querySelector(".frame")).animationName), "none");
  assert.equal(await b.evaluate(() => localStorage.getItem("tailzap.calm")), "1");
  await close(a, b);
});

/** Notes every line of a call that isn't locked in the very next moment after it came into being. */
const strict = () => {
  window.open = [];
  const Call = window.RTCPeerConnection;
  for (const name of ["addTransceiver", "setRemoteDescription"]) {
    const original = Call.prototype[name];
    Call.prototype[name] = function (...words) {
      const result = original.apply(this, words);
      const look = () => {
        const { port1, port2 } = new MessageChannel();
        port1.onmessage = () => {
          for (const { sender, receiver } of this.getTransceivers()) {
            if (!sender.transform) window.open.push(`${receiver.track.kind} out`);
            if (!receiver.transform) window.open.push(`${receiver.track.kind} in`);
          }
        };
        port2.postMessage(null);
      };
      if (name === "addTransceiver") look();
      else result.then(look);
      return result;
    };
  }
};

// Chromium decides in this moment, and never tells. Up to version 158, it doesn't change its mind either.
test("no frame can pass around the encryption, not even in the first moment", async () => {
  const a = await open(server.url, `(${spy})(); (${strict})();`);
  const { b } = await meet(a, (link) => open(link, `(${spy})(); (${strict})();`));
  await flowing(a, b);
  for (const page of [a, b]) {
    assert.deepEqual(await page.evaluate(() => window.open), []);
    assert.equal(await page.evaluate(() => window.seen.calls.at(-1).getConfiguration().encodedInsertableStreams), true);
  }
  await close(a, b);
});

test("without the key there is no picture", async () => {
  // This person's browser takes part in the call, but skips the decryption, and lets everything pass.
  const deaf = () => {
    Object.defineProperty(RTCRtpReceiver.prototype, "transform", { set() {}, get: () => null });
    const Call = window.RTCPeerConnection;
    window.RTCPeerConnection = class extends Call {
      constructor(config) {
        super({ ...config, encodedInsertableStreams: false });
      }
    };
  };
  const a = await open();
  const { b } = await meet(a, (link) => open(link, `(${spy})();(${deaf})();`));
  await flowing(a);
  await b.waitForTimeout(2_000);
  const { bytes, decoded } = await arrived(b);
  assert.ok(bytes > 50_000, `only ${bytes} bytes came`);
  assert.equal(decoded, 0, "an encrypted frame was shown");
  await close(a, b);
});

test("mute, camera off and camera on", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await flowing(a, b);
  await a.click("#mic");
  // The digits are asked for first, in the same place.
  await b.click("[data-do=same]");
  await b.waitForFunction(() => document.querySelector("#call-note").textContent === "They are muted");
  assert.ok(await b.isVisible("#call-note"));
  await a.click("#camera");
  await b.waitForSelector("#them-dark", { state: "visible" });
  assert.equal(await a.evaluate(() => document.querySelector("#me").srcObject.getVideoTracks()[0].readyState), "ended");
  await a.click("#camera");
  await a.click("#mic");
  await b.waitForSelector("#them-dark", { state: "hidden" });
  await flowing(a, b);
  await close(a, b);
});

test("after hanging up, the same link works again", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  const first = await a.textContent("#code");
  await b.click("[data-do=end]");
  await Promise.all([until(a, "over"), until(b, "over")]);
  assert.equal(await a.textContent("#over-title"), "They hung up.");
  assert.equal(await b.textContent("#over-title"), "Call ended.");
  assert.equal(await b.evaluate(() => document.querySelector("#me").srcObject), null, "the camera is off");
  await b.click("#over-first");
  await a.click("#over-first");
  await Promise.all([until(a, "call"), until(b, "call")]);
  await flowing(a, b);
  assert.notEqual(await a.textContent("#code"), first, "a new call has new keys");
  await close(a, b);
});

test("someone who reloads the page can come back", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  b.on("dialog", (question) => question.accept());
  await b.reload();
  await until(a, "over", 20_000);
  await until(b, "join");
  await a.click("#over-first");
  await b.click("[data-do=join]");
  await Promise.all([until(a, "call"), until(b, "call")]);
  await flowing(a, b);
  await close(a, b);
});

test("a third person is told that the call is full, and the call goes on", async () => {
  const a = await open();
  const { b, link } = await meet(a, open);
  const c = await open(link);
  await c.click("[data-do=join]");
  await until(c, "over");
  assert.equal(await c.textContent("#over-title"), "Two people are already in this call.");
  assert.deepEqual(await c.evaluate(() => window.seen.calls.length), 0, "nothing connects to them");
  for (const page of [a, b]) {
    await page.locator("#talk .tells", { hasText: "Someone else opened your link. They can’t get in" }).waitFor({ state: "attached" });
  }
  await flowing(a, b);
  await close(a, b, c);
});

test("a call survives losing the handshake server", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  for (const page of [a, b]) {
    await page.evaluate(() => window.seen.sockets.at(-1).close());
  }
  await flowing(a, b);
  for (const page of [a, b]) {
    await page.waitForFunction(() => window.seen.sockets.length > 1 && window.seen.sockets.at(-1).readyState === 1);
    assert.equal(await stage(page), "call");
  }
  await flowing(a, b);
  await close(a, b);
});

test("damaged links and blocked cameras are explained", async () => {
  const cut = await open(`${server.url}#AfRVV3lxRVV3`);
  await until(cut, "over");
  assert.equal(await cut.textContent("#over-title"), "This link is not complete.");
  const shy = await open(server.url, () => {
    navigator.mediaDevices.getUserMedia = async () => {
      throw new DOMException("no", "NotAllowedError");
    };
  });
  await shy.click("[data-do=start]");
  await shy.click("[data-do=direct-ok]");
  await until(shy, "over");
  assert.equal(await shy.textContent("#over-title"), "tailzap can’t see you yet.");
  await shy.click("#over-second");
  await shy.click("[data-do=start-dark]");
  await shy.click("[data-do=direct-ok]");
  await until(shy, "over");
  assert.equal(await shy.textContent("#over-title"), "tailzap can’t hear you yet.");
  await close(cut, shy);
});

test("a link that opens inside another app says what to do", async () => {
  const inside = () => Object.defineProperty(Navigator.prototype, "mediaDevices", { get: () => undefined });
  const a = await open();
  await a.click("[data-do=start]");
  await a.click("[data-do=direct-ok]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  const link = await a.inputValue("#link");
  const b = await open(link, inside);
  await until(b, "over");
  assert.equal(await b.textContent("#over-title"), "Open this in your browser.");
  await b.click("#over-first");
  await b.waitForFunction(() => document.querySelector("#over-first").textContent === "Copied");
  assert.equal(await b.evaluate(() => navigator.clipboard.readText()), link);
  await close(a, b);
});

test("a page that slept in the background takes its place again", async () => {
  // A phone puts the page to sleep while its owner sends the link in another app.
  const drowsy = () => {
    window.asleep = false;
    Object.defineProperty(Document.prototype, "hidden", { get: () => window.asleep });
  };
  const sleep = (page, asleep) =>
    page.evaluate((asleep) => {
      window.asleep = asleep;
      document.dispatchEvent(new Event("visibilitychange"));
    }, asleep);
  const a = await open(server.url, `(${spy})();(${drowsy})();`);
  await a.click("[data-do=start]");
  await a.click("[data-do=direct-ok]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  const sockets = () => a.evaluate(() => window.seen.sockets.length);
  await a.waitForFunction(() => window.seen.sockets.at(-1)?.readyState === 1);
  const before = await sockets();
  await sleep(a, true);
  await a.waitForTimeout(500);
  await sleep(a, false);
  await a.waitForTimeout(500);
  assert.equal(await sockets(), before, "a short look at something else changes nothing");
  await sleep(a, true);
  // Long enough for a ping, and for giving up if no answer came.
  await a.waitForTimeout(33_000);
  assert.equal(await sockets(), before, "waiting needs only one connection");
  await sleep(a, false);
  await a.waitForFunction((before) => window.seen.sockets.length === before + 1, before);
  const b = await open(await a.inputValue("#link"));
  await b.click("[data-do=join]");
  await Promise.all([until(a, "call"), until(b, "call")]);
  await flowing(a, b);
  await close(a, b);
});

test("networks that block direct calls are explained", async () => {
  // Neither browser learns where the other one is.
  const lost = () => {
    RTCPeerConnection.prototype.addIceCandidate = async () => {};
  };
  const blocked = `(${spy})();(${lost})();`;
  const a = await open(server.url, blocked);
  await a.click("[data-do=start]");
  await a.click("#direct-skip");
  await a.click("[data-do=direct-ok]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  const b = await open(await a.inputValue("#link"), blocked);
  await b.click("[data-do=join]");
  await a.waitForFunction(() => document.querySelector("#status").textContent.startsWith("Still trying"), null, { timeout: 20_000 });
  await Promise.all([until(a, "over", 40_000), until(b, "over", 40_000)]);
  assert.equal(await b.textContent("#over-title"), "Your networks block direct calls.");
  // The note was ticked away, so the next call starts at once.
  await a.click("#over-second");
  await a.click("#settings [data-do=close]");
  await a.goto(String(server.url));
  await until(a, "invite");
  await close(a, b);
});

test("a pasted link opens the call, with one tap or by hand", async () => {
  const a = await open();
  await a.click("[data-do=start]");
  await a.click("[data-do=direct-ok]");
  await a.waitForFunction(() => document.querySelector("#link").value.includes("#"));
  const link = await a.inputValue("#link");
  const b = await open();
  await b.click("#home [data-do=paste]");
  await b.evaluate(() => navigator.clipboard.writeText("no link at all"));
  await b.click("#paste-clip");
  await b.waitForFunction(() => document.querySelector("#paste-problem").textContent === "This is not a tailzap link.");
  await b.evaluate((link) => navigator.clipboard.writeText(`Join me! ${link}`), link);
  await b.click("#paste-clip");
  await until(b, "join");
  assert.equal(await b.isVisible("#paste"), false, "the window is gone, so everybody sees what has happened");
  await b.click("[data-do=join]");
  await Promise.all([until(a, "call"), until(b, "call")]);
  await b.click("#end");
  await until(a, "over");
  // By hand, and to another server.
  const c = await open();
  await c.click("#home [data-do=paste]");
  await c.fill("#paste-text", link.replace("127.0.0.1", "localhost"));
  await c.click("#paste-form [type=submit]");
  await c.waitForURL(/localhost/);
  await until(c, "join");
  await close(a, b, c);
});

test("the call fills the screen, and the buttons get out of the way", async () => {
  const size = { width: 1200, height: 720 };
  const wide = { size, touch: false };
  const a = await open(server.url, spy, wide);
  const { b } = await meet(a, open);
  const box = () => a.evaluate(() => {
    const { x, y, width, height } = document.querySelector("#them").getBoundingClientRect();
    return { x, y, width, height };
  });
  assert.ok((await box()).width < 500, "at first, the picture is as slim as a phone");
  assert.ok(await a.isVisible("#chat"));
  await a.click("#full");
  await a.waitForFunction(() => document.fullscreenElement === document.documentElement);
  await a.waitForFunction(() => {
    const { x, y, width, height } = document.querySelector("#them").getBoundingClientRect();
    return x === 0 && y === 0 && width === innerWidth && height === innerHeight;
  });
  assert.equal(await a.getAttribute("#full", "aria-label"), "Leave full screen");
  await a.waitForSelector("#bar", { state: "hidden", timeout: 8_000 });
  await a.mouse.move(400, 300);
  await a.waitForSelector("#bar", { state: "visible" });
  // As with the Escape key.
  await a.evaluate(() => document.exitFullscreen());
  await a.waitForFunction(() => document.body.dataset.full === "no");
  await a.waitForFunction(() => document.querySelector("#them").getBoundingClientRect().width < 500);
  await a.click("#full");
  await b.click("#end");
  await until(a, "over");
  assert.equal(await a.evaluate(() => document.body.dataset.full), "no", "the end of the call ends it too");
  await a.waitForFunction(() => !document.fullscreenElement);
  await close(a, b);
});

test("a picture of the call shows both people, and the other one is told", async () => {
  const a = await open(server.url, `${as("ana")} window.wall = "#00ff00"; window.pose = { gone: true };`);
  const { b } = await meet(a, (link) => open(link, `${as("leo")} window.wall = "#ff0000"; window.pose = { gone: true };`));
  await flowing(a, b);
  await a.waitForTimeout(700);
  const [file] = await Promise.all([a.waitForEvent("download"), a.click("#shot")]);
  assert.match(file.suggestedFilename(), /^tailzap 20\d\d-\d\d-\d\d \d\d\.\d\d\.\d\d\.jpg$/);
  const bytes = readFileSync(await file.path());
  assert.deepEqual([...bytes.subarray(0, 3)], [0xff, 0xd8, 0xff], "it is a JPEG file");
  const looks = await b.evaluate(async (base64) => {
    const bytes = Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes], { type: "image/jpeg" }));
    const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
    const pen = canvas.getContext("2d", { willReadFrequently: true });
    pen.drawImage(image, 0, 0);
    const frame = document.querySelector("#frame").getBoundingClientRect();
    const small = document.querySelector("#me-box").getBoundingClientRect();
    const scale = image.width / frame.width;
    const at = (x, y) => [...pen.getImageData(Math.round(x * scale), Math.round(y * scale), 1, 1).data].slice(0, 3);
    return {
      shape: image.height / image.width / (frame.height / frame.width),
      large: at(frame.width / 2, frame.height / 2),
      small: at(small.x + small.width / 2, small.y + small.height / 2),
      line: at(small.x - 1.5, small.y + small.height / 2),
    };
  }, bytes.toString("base64"));
  assert.ok(Math.abs(looks.shape - 1) < 0.01);
  const [red, green] = [([r, g, b]) => r > 180 && g < 80 && b < 80, ([r, g, b]) => g > 180 && r < 80 && b < 80];
  assert.ok(red(looks.large), `the other person is large: ${looks.large}`);
  assert.ok(green(looks.small), `the own picture is small: ${looks.small}`);
  assert.ok(looks.line.every((value) => value > 200), `with a white line: ${looks.line}`);
  await b.locator("#words .tells", { hasText: "They took a picture of the call" }).waitFor();
  await a.locator("#words .tells", { hasText: "Picture saved in your downloads" }).waitFor();
  assert.deepEqual([...a.problems, ...b.problems], []);
  await close(a, b);
});

test("a link to YouTube comes with its picture, and nobody's browser asks YouTube", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  const elsewhere = [];
  for (const page of [a, b]) {
    page.on("request", (request) => {
      if (!request.url().startsWith(String(server.url)) && !request.url().startsWith("blob:")) elsewhere.push(request.url());
    });
  }
  const films = [];
  b.on("request", (request) => request.url().includes("/film/") && films.push(request.url()));
  await a.click("#chat-open");
  await b.click("#chat-open");
  await a.fill("#say-text", "Look! https://youtu.be/aBcDeFgHi_1?si=tracking");
  await a.press("#say-text", "Enter");
  for (const [page, whose] of [[a, ".mine"], [b, ":not(.mine)"]]) {
    const card = page.locator(`#talk li${whose} .film`);
    await card.waitFor();
    assert.equal(await card.getAttribute("href"), "https://www.youtube.com/watch?v=aBcDeFgHi_1");
    assert.equal(await card.getAttribute("rel"), "noopener noreferrer");
    assert.equal(await card.locator("strong").textContent(), "Gatos <b>y más</b> ⚡", "a title is only text");
    await page.waitForFunction(() => document.querySelector("#talk .film img").naturalWidth === 400);
  }
  assert.deepEqual(films, [], "the other person's browser didn't even ask our server");
  assert.deepEqual(elsewhere, []);
  assert.deepEqual(asked.map(([url]) => new URL(url).hostname).sort(), ["i.ytimg.com", "www.youtube.com"]);
  assert.ok(asked.every(([, headers]) => !/cookie|forwarded|connecting|referer|user-agent/.test(headers)), JSON.stringify(asked));
  // A film that doesn't exist is just a link. So are other pages.
  await a.fill("#say-text", "https://www.youtube.com/watch?v=00000000000");
  await a.press("#say-text", "Enter");
  await b.locator("#talk a", { hasText: "00000000000" }).waitFor();
  await a.waitForTimeout(700);
  assert.equal(await b.locator("#talk .film").count(), 1);
  // Other sites can't use our server for this.
  assert.equal((await fetch(new URL("/film/aBcDeFgHi_1", server.url))).status, 403);
  await close(a, b);
});

test("a microphone that gives nothing is noticed on both sides", async () => {
  // This one is there, but as silent as a switched off headset.
  const silent = () => {
    const ask = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
    navigator.mediaDevices.getUserMedia = async (wish) => {
      const stream = await ask(wish);
      for (const track of stream.getAudioTracks()) stream.removeTrack(track);
      if (window.microphone !== "none") {
        window.context = new AudioContext();
        stream.addTrack(window.context.createMediaStreamDestination().stream.getAudioTracks()[0]);
      }
      return stream;
    };
  };
  const a = await open();
  const { b, link } = await meet(a, (link) => open(link, `(${spy})();(${silent})();`));
  await a.click("[data-do=same]");
  await b.click("[data-do=same]");
  await a.waitForFunction(() => Number(document.querySelector("#mic").style.getPropertyValue("--voice")) > 0.02, null, { timeout: 10_000 });
  await b.locator("#call-note", { hasText: "Your microphone is silent" }).waitFor({ timeout: 20_000 });
  await b.click("#mic");
  await b.locator("#call-note", { hasText: "Your microphone is silent" }).waitFor({ state: "hidden" });
  await b.click("#end");
  await until(a, "over");
  const c = await open(link, `(${spy})(); window.microphone = "none"; (${silent})();`);
  await c.click("[data-do=join]");
  await a.click("#over-first");
  await Promise.all([until(a, "call"), until(c, "call")]);
  await c.click("[data-do=same]");
  await a.click("[data-do=same]");
  await c.locator("#call-note", { hasText: "There is no microphone here" }).waitFor();
  await a.locator("#call-note", { hasText: "They are muted" }).waitFor();
  await close(a, b, c);
});
