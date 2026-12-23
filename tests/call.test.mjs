// Whole calls between two browser windows, with the real handshake server in between.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { serve } from "./server.mjs";
import { launch, meet, person, stage, until } from "./browser.mjs";

let server, browser;
before(async () => {
  server = await serve({ page: true });
  browser = await launch();
});
after(async () => {
  await browser.close();
  await server.stop();
});

/** Keeps hold of the browser objects that the page creates, so that a test can look at them. */
const spy = () => {
  window.seen = { calls: [], sockets: [], sent: [] };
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
  const send = RTCDataChannel.prototype.send;
  RTCDataChannel.prototype.send = function (data) {
    window.seen.sent.push(new TextDecoder("latin1").decode(data));
    return send.call(this, data);
  };
};

const open = (link, before = spy) => person(browser, link ?? server.url, { before });
const close = (...pages) => Promise.all(pages.map((page) => page.context().close()));

/** What has arrived from the other person. */
const arrived = (page) =>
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
async function flowing(...pages) {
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
  assert.equal(await a.textContent("#dtls"), "DTLS 1.3");
  await close(a, b);
});

test("messages arrive, and leave the browser sealed", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await a.fill("#say-text", "  meow <b>meow</b> 猫 ");
  await a.press("#say-text", "Enter");
  await b.waitForSelector("#words li");
  assert.equal(await b.textContent("#words li"), "meow <b>meow</b> 猫");
  assert.equal(await a.textContent("#words li.mine"), "meow <b>meow</b> 猫");
  const sent = await a.evaluate(() => window.seen.sent.join("\n"));
  assert.ok(!sent.includes("meow"), "the message was sent in the clear");
  await close(a, b);
});

test("splashes appear on both sides", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await a.click("#splash");
  await a.waitForTimeout(3_000);
  /** How many pixels of the canvas over the picture are not empty. */
  const painted = (page, id) =>
    page.evaluate((id) => {
      const from = document.querySelector(id);
      const copy = Object.assign(document.createElement("canvas"), { width: 60, height: 120 });
      const pen = copy.getContext("2d");
      return new Promise((done) =>
        requestAnimationFrame(() => {
          pen.drawImage(from, 0, 0, 60, 120);
          done(pen.getImageData(0, 0, 60, 120).data.filter((value, at) => at % 4 === 3 && value > 0).length);
        }),
      );
    }, id);
  for (let number = 0; number < 8; number++) {
    assert.ok((await painted(a, `#splash-${number} canvas`)) > 300, `button ${number} has a picture`);
    await a.click(`#splash-${number}`);
    let most = [0, 0];
    for (let look = 0; look < 6; look++) {
      await a.waitForTimeout(180);
      const now = await Promise.all([painted(a, "#fx"), painted(b, "#fx")]);
      most = most.map((value, at) => Math.max(value, now[at]));
    }
    assert.ok(Math.min(...most) > 200, `splash ${number} painted ${most}`);
    await a.waitForTimeout(1_600);
  }
  assert.deepEqual(await Promise.all([painted(a, "#fx"), painted(b, "#fx")]), [0, 0], "nothing stays behind");
  await a.mouse.dblclick(60, 420);
  await b.waitForTimeout(600);
  assert.ok((await painted(b, "#fx")) > 200, "a double tap sends hearts");
  await close(a, b);
});

test("without the key there is no picture", async () => {
  // This person's browser takes part in the call, but skips the decryption.
  const deaf = () => {
    Object.defineProperty(RTCRtpReceiver.prototype, "transform", { set() {}, get: () => null });
  };
  const a = await open();
  const { b } = await meet(a, (link) => open(link, `(${spy})();(${deaf})();`));
  await flowing(a);
  await b.waitForTimeout(2_000);
  const { received, decoded } = await arrived(b);
  assert.ok(received > 10, `only ${received} frames came`);
  assert.equal(decoded, 0, "an encrypted frame was shown");
  await close(a, b);
});

test("mute, camera off and camera on", async () => {
  const a = await open();
  const { b } = await meet(a, open);
  await flowing(a, b);
  await a.click("#mic");
  await b.waitForFunction(() => document.querySelector("#call-note").textContent === "They are muted");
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
  await close(cut, shy);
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
