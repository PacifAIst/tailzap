// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// Runs the built handshake server and the page on this computer, as Cloudflare would.
import { Miniflare, convertV4MiniflareOptions } from "miniflare";
import { fileURLToPath } from "node:url";

const at = (path) => fileURLToPath(new URL(`../${path}`, import.meta.url));

export async function serve({ host = "127.0.0.1", port = 0, tls = "TLSv1.3", vars = {}, page = false, https, outside } = {}) {
  const options = convertV4MiniflareOptions({
    host,
    port,
    modulesRoot: at("crates/tz-signal/build"),
    modules: [
      { type: "ESModule", path: at("crates/tz-signal/build/index.js") },
      { type: "CompiledWasm", path: at("crates/tz-signal/build/index_bg.wasm") },
    ],
    compatibilityDate: "2026-12-01",
    durableObjects: { ROOM: { className: "Room", useSQLite: true } },
    bindings: vars,
    cf: { tlsVersion: tls },
    // What the server gets when it asks another site.
    ...(outside && { outboundService: outside }),
    // A key and a certificate, for browsers that insist on a secure address.
    ...(https && { https: true, httpsKey: https.key, httpsCert: https.certificate }),
    ...(page && {
      assets: {
        directory: at("dist"),
        routerConfig: { has_user_worker: true, static_routing: { user_worker: ["/r/*", "/film/*"] } },
      },
    }),
  });
  const server = new Miniflare(options);
  const url = await server.ready;
  return { url, stop: () => server.dispose() };
}
