// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// The handshake server, running in Cloudflare's own runtime.
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { after, before, test } from "node:test";
import { setTimeout as wait } from "node:timers/promises";
import WebSocket from "ws";
import { serve } from "./server.mjs";

const name = () => randomBytes(16).toString("hex");
let server;
before(async () => void (server = await serve()));
after(() => server.stop());

/** One connection that remembers what it has received. */
async function join(room, device = name(), { origin, at = server } = {}) {
  const url = new URL(`/r/${room}/${device}`, at.url);
  const socket = new WebSocket(url, { origin: origin ?? at.url.origin });
  const inbox = [];
  const closed = new Promise((done) => socket.on("close", (code) => done(code)));
  socket.on("message", (data, binary) => inbox.push(binary ? data : data.toString()));
  await new Promise((done, failed) => {
    socket.on("open", done);
    socket.on("error", failed);
  });
  return { socket, inbox, closed, device, send: (data) => socket.send(data) };
}
const settle = () => wait(150);

test("two people meet and exchange sealed messages", async () => {
  const room = name();
  const a = await join(room);
  await settle();
  assert.deepEqual(a.inbox, [], "nothing happens while A is alone");
  const b = await join(room);
  await settle();
  assert.deepEqual([a.inbox, b.inbox], [["first"], ["second"]]);
  const [one, two] = [randomBytes(1_700), randomBytes(16 * 1024)];
  a.send(one);
  b.send(two);
  b.send("first"); // Text from a visitor goes nowhere, so nobody can pretend to be the server.
  await settle();
  assert.deepEqual(a.inbox, ["first", two]);
  assert.deepEqual(b.inbox, ["second", one]);
});

test("a third person is told that the room is full", async () => {
  const room = name();
  const [a, b] = [await join(room), await join(room)];
  const c = await join(room);
  assert.equal(await c.closed, 4001);
  a.send(Buffer.from("still here"));
  await settle();
  assert.deepEqual(b.inbox.at(-1), Buffer.from("still here"));
  assert.deepEqual([a.inbox, c.inbox], [["first", "knock"], []], "A and B are told, and C hears nothing");
  assert.ok(b.inbox.includes("knock"));
});

test("other rooms hear nothing", async () => {
  const [a, b] = [await join(name()), await join(name())];
  a.send(Buffer.from("hello?"));
  await settle();
  assert.deepEqual([a.inbox, b.inbox], [[], []]);
});

test("the same device takes back its place", async () => {
  const room = name();
  const [a, b] = [await join(room), await join(room)];
  const again = await join(room, b.device);
  assert.equal(await b.closed, 4003);
  await settle();
  assert.deepEqual(a.inbox, ["first", "first"], "B has not left");
  assert.deepEqual(again.inbox, ["second"]);
  again.send(Buffer.from("back"));
  await settle();
  assert.deepEqual(a.inbox.at(-1), Buffer.from("back"));
});

test("when one leaves, the other hears it and someone new can come", async () => {
  const room = name();
  const [a, b] = [await join(room), await join(room)];
  a.socket.close();
  await a.closed;
  await settle();
  assert.deepEqual(b.inbox, ["second", "gone"]);
  const c = await join(room);
  await settle();
  assert.deepEqual([b.inbox.at(-1), c.inbox], ["first", ["second"]]);
});

test("pings are answered", async () => {
  const a = await join(name());
  a.send("ping");
  await settle();
  assert.deepEqual(a.inbox, ["pong"]);
});

test("too much and too many", async () => {
  const room = name();
  const [a, b] = [await join(room), await join(room)];
  a.send(randomBytes(16 * 1024 + 1));
  assert.equal(await a.closed, 1009);
  assert.ok(!b.inbox.some((message) => message.length > 16 * 1024));
  const c = await join(room);
  for (let n = 0; n < 501; n++) c.send(Buffer.from([n]));
  assert.equal(await c.closed, 4004);
  await settle();
  assert.equal(b.inbox.filter((message) => typeof message !== "string").length, 500);
});

test("rooms expire", async () => {
  const short = await serve({ vars: { ROOM_SECONDS: "2" } });
  try {
    const room = name();
    const [a, b] = [await join(room, name(), { at: short }), await join(room, name(), { at: short })];
    const start = Date.now();
    assert.deepEqual([await a.closed, await b.closed], [4002, 4002]);
    assert.ok(Date.now() - start > 1_000);
  } finally {
    await short.stop();
  }
});

test("only our own page may connect, and only with TLS 1.3", async () => {
  await assert.rejects(join(name(), name(), { origin: "https://example.com" }), /403/);
  await assert.rejects(join(name(), "short"), /404/);
  const plain = await fetch(new URL(`/r/${name()}/${name()}`, server.url));
  assert.equal(plain.status, 426);
  const old = await serve({ tls: "TLSv1.2" });
  try {
    await assert.rejects(join(name(), name(), { at: old }), /403/);
  } finally {
    await old.stop();
  }
});

test("someone who lost the connection gives up the place", { skip: !process.env.SLOW }, async () => {
  const room = name();
  const [a, b] = [await join(room), await join(room)];
  const alive = setInterval(() => a.send("ping"), 20_000);
  await wait(95_000);
  const c = await join(room);
  await settle();
  clearInterval(alive);
  assert.equal(await b.closed, 4002, "B was silent for too long");
  assert.deepEqual(c.inbox, ["second"]);
});
