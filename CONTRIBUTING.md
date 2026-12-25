<!-- Copyright (C) 2026 Manuel Herrador Muñoz
     SPDX-License-Identifier: AGPL-3.0-only -->

# Contributing to tailzap

Thank you for your help! A few things before you start:

- **Found a problem?** Open an issue, and say which browser or phone you use. If it is about security, please don't:
  [SECURITY.md](SECURITY.md) says where to report it instead.
- **A larger change?** Open an issue first, so that we can talk about it before you spend your time on it.
- **Your first pull request** has to say that you agree to the [Contributor Licence Agreement](CLA.md). You keep
  your copyright. The author of tailzap may then also offer your work under other licences than the AGPL.
- **New files** start with the same two lines as all the others. A test checks that:

  ```
  Copyright (C) 2026 Manuel Herrador Muñoz
  SPDX-License-Identifier: AGPL-3.0-only
  ```

- **New words** on the page go into `crates/tz-web/src/words.rs`, in all four languages. If you don't speak one of
  them, say so, and somebody else will help.
- **Before you send it**, run what the last job will run as well:

  ```sh
  cargo fmt --all
  cargo clippy --workspace --exclude tz-signal --all-targets -- -D warnings
  cargo test --workspace --exclude tz-signal
  cargo xtask build && cd tests && npm ci && npm test
  ```
