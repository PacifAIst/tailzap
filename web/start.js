// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// Loads the page's program. It is written in Rust: crates/tz-web.
import init from "./tz_web.js";
init().catch((error) => {
  console.error(error);
  document.body.dataset.stage = "old";
});
