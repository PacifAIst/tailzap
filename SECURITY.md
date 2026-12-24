# Security

tailzap is young, and nobody outside the project has reviewed it. Please don't bet your safety on it yet.

## Report a problem

Please don't open a public issue. Use **Security > Report a vulnerability** on GitHub, which only the
maintainers can read.

## What is protected, and how

| What | How |
|---|---|
| Sound, picture, messages | Encrypted from browser to browser with keys that change every 2 minutes. Reading them takes breaking X25519 *and* ML-KEM-1024, and the browser's own DTLS underneath |
| The handshake | Sealed with a key from the link. The server carries it but can't read, change or repeat it |
| Someone in between | Both people see the same six digits only if there is nobody |
| The keys | Live in a worker of their own and are never given to the page, stored or sent |
| The page | A strict Content Security Policy: nothing from other sites, no inline code |
| Your face | Things to wear are put on by your own device. Where your face is never leaves it, and nothing is stored |

[docs/PROTOCOL.md](docs/PROTOCOL.md) has every byte of it, and section 8 says what is **not** protected.

## How it is checked

- ML-KEM-1024 against the official NIST values, and against a second library. X25519 against RFC 7748.
- A recorded call, recomputed byte by byte by a separate program in another language.
- Every byte of the handshake and of a frame changed in turn: nothing changed is ever accepted.
- A server that damages, repeats and drops messages, and someone in between who holds the link.
- Whole calls in Chromium and Firefox, between separate networks behind routers.
