// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// Loads the program that looks at the camera picture, in a worker. It is written in Rust: crates/tz-face.
import init from "./tz_face.js";

// The page may give orders before the program is there. Browsers would lose them, so they wait here.
const early = [];
const keep = ({ data }) => early.push(data);
addEventListener("message", keep);
try {
  await init();
  removeEventListener("message", keep);
  for (const data of early) dispatchEvent(new MessageEvent("message", { data }));
} catch (error) {
  console.warn(error);
  postMessage(null);
}
