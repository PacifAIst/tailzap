// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// Loads the program that holds the keys, in a worker. It is written in Rust: crates/tz-cipher.
import init from "./tz_cipher.js";
await init();
