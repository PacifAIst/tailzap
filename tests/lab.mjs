// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// A small internet on one Linux computer (needs root). Two people sit behind their own routers, and
// person A also has a mobile network:
//
//   a: wlan0 192.168.1.10 --- [home router A, 203.0.113.21] ---+
//   a: wwan0 10.20.0.10   --- [mobile network, 203.0.113.22] --+--- server 203.0.113.10
//   b: eth0  192.168.1.20 --- [home router B, 203.0.113.31] ---+    (page, handshake, STUN, TURN)
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { findChromium } from "./browser.mjs";

const PORT = 8787;
export const ORIGIN = `http://203.0.113.10:${PORT}`;
export const STUN = "stun:203.0.113.10:3478";
export const TURN = { address: "turn:203.0.113.10:3478?transport=udp", user: "cat", password: "nap" };

const run = (command, ...options) => execFileSync(command, options.map(String), { stdio: "pipe" }).toString();
const inside = (space, command, ...options) => run("ip", "netns", "exec", `tz-${space}`, command, ...options);

export function possible() {
  try {
    run("ip", "netns", "add", "tz-probe");
    run("ip", "netns", "del", "tz-probe");
    run("turnserver", "--version");
    return process.getuid() === 0;
  } catch (error) {
    return /turnserver/.test(error.path ?? "") ? false : process.getuid() === 0 && !/netns/.test(String(error));
  }
}

const SPACES = ["net", "srv", "home1", "mobile", "home2", "a", "b"];

/**
 * Connects two places with a cable. It is made right there: in between, Ubuntu would see it, and give every
 * cable with the same name the same hardware address.
 */
function cable([one, oneName, oneAddress], [two, twoName, twoAddress]) {
  inside(one, "ip", "link", "add", oneName, "type", "veth", "peer", "name", twoName, "netns", `tz-${two}`);
  for (const [space, name, address] of [[one, oneName, oneAddress], [two, twoName, twoAddress]]) {
    if (address) inside(space, "ip", "addr", "add", `${address}/24`, "dev", name);
    inside(space, "ip", "link", "set", name, "up");
  }
}

function toInternet(space, name, address) {
  cable([space, name, address], ["net", `n-${space}`, null]);
  inside("net", "ip", "link", "set", `n-${space}`, "master", "bridge");
}

/** Everything that is not in the lab: packets go there and are never seen again. */
function restOfTheWorld(space) {
  inside(space, "ip", "link", "add", "world", "type", "bridge");
  inside(space, "ip", "link", "set", "world", "arp", "off", "up");
  inside(space, "ip", "route", "add", "default", "dev", "world");
}

/** `strict` routers use a new port for every destination, so STUN can't find a way through them. */
export async function build({ strict = false } = {}) {
  clear();
  for (const space of SPACES) {
    run("ip", "netns", "add", `tz-${space}`);
    inside(space, "ip", "link", "set", "lo", "up");
  }
  inside("net", "ip", "link", "add", "bridge", "type", "bridge");
  inside("net", "ip", "link", "set", "bridge", "up");
  toInternet("srv", "eth0", "203.0.113.10");
  restOfTheWorld("srv");
  for (const [router, outside] of [["home1", "203.0.113.21"], ["mobile", "203.0.113.22"], ["home2", "203.0.113.31"]]) {
    toInternet(router, "wan", outside);
    restOfTheWorld(router);
    inside(router, "sysctl", "-qw", "net.ipv4.ip_forward=1");
    const hide = ["-t", "nat", "-A", "POSTROUTING", "-o", "wan", "-j", "MASQUERADE"];
    inside(router, "iptables", ...hide, ...(strict ? ["--random-fully"] : []));
    // Like any home router: nothing comes in that was not asked for, neither through it nor to it.
    inside(router, "iptables", "-A", "INPUT", "-i", "wan", "-m", "state", "--state", "ESTABLISHED,RELATED", "-j", "ACCEPT");
    inside(router, "iptables", "-A", "INPUT", "-i", "wan", "-j", "DROP");
    inside(router, "iptables", "-A", "FORWARD", "-i", "wan", "-m", "state", "--state", "ESTABLISHED,RELATED", "-j", "ACCEPT");
    inside(router, "iptables", "-A", "FORWARD", "-i", "wan", "-j", "DROP");
  }
  cable(["a", "wlan0", "192.168.1.10"], ["home1", "lan", "192.168.1.1"]);
  cable(["a", "wwan0", "10.20.0.10"], ["mobile", "lan", "10.20.0.1"]);
  cable(["b", "eth0", "192.168.1.20"], ["home2", "lan", "192.168.1.1"]);
  inside("a", "ip", "route", "add", "default", "via", "192.168.1.1", "dev", "wlan0", "metric", 100);
  inside("a", "ip", "route", "add", "default", "via", "10.20.0.1", "dev", "wwan0", "metric", 600);
  inside("b", "ip", "route", "add", "default", "via", "192.168.1.1", "dev", "eth0");

  const turn = background("srv", "turnserver", "-n", "--listening-ip=203.0.113.10", "--relay-ip=203.0.113.10",
    "--listening-port=3478", "--lt-cred-mech", `--user=${TURN.user}:${TURN.password}`, "--realm=tailzap", "--no-tls",
    "--no-dtls", "--no-cli", "--log-file=/dev/null", "--pidfile=/tmp/tailzap-lab-turn.pid");
  const page = background("srv", process.execPath, fileURLToPath(new URL("lab-server.mjs", import.meta.url)), PORT);
  await new Promise((done, failed) => {
    page.stdout.on("data", (text) => String(text).includes("ready") && done());
    page.on("exit", () => failed(new Error("the server did not start")));
  });
  return {
    /** Starts a browser in one of the two homes. */
    browser(space) {
      const starter = join(mkdtempSync(join(tmpdir(), "tailzap-")), "chrome");
      writeFileSync(starter, `#!/bin/sh\nexec ip netns exec tz-${space} ${findChromium()} "$@"\n`);
      chmodSync(starter, 0o755);
      return { executablePath: starter, args: ["--no-proxy-server", `--unsafely-treat-insecure-origin-as-secure=${ORIGIN}`] };
    },
    /** Person A walks out of the house: the Wi-Fi is gone, the phone uses mobile data. */
    leaveWifi: () => inside("a", "ip", "link", "set", "wlan0", "down"),
    /** Pulls or plugs the cable of a router. */
    cable: (router, state) => inside(router, "ip", "link", "set", "wan", state),
    stop() {
      turn.kill();
      page.kill();
      clear();
    },
  };
}

function background(space, command, ...options) {
  const all = ["netns", "exec", `tz-${space}`, command, ...options.map(String)];
  const child = spawn("ip", all, { stdio: ["ignore", "pipe", "ignore"] });
  // Nothing may stay behind, whatever happens to the test.
  process.on("exit", () => child.kill());
  return child;
}

function clear() {
  const known = run("ip", "netns", "list");
  for (const space of SPACES) {
    if (known.includes(`tz-${space}`)) run("ip", "netns", "del", `tz-${space}`);
  }
}
