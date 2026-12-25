// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// The sound thread of a browser can't read text. The loader of our program expects that it can, but
// never needs it.
globalThis.TextDecoder ??= class {
  decode() {
    return "";
  }
};
