# Security

tailzap is young, and nobody outside the project has reviewed it. Please don't bet your safety on it yet.

## Report a problem

Please don't open a public issue. Use **Security > Report a vulnerability** on GitHub, which only the
maintainers can read.

## What is protected, and how

| What | How |
|---|---|
| Sound, picture, messages, files | Encrypted from device to device with keys that change every 2 minutes. Reading them takes breaking X25519 *and* ML-KEM-1024, and the browser's own DTLS underneath |
| The handshake | Sealed with a key from the link. The server carries it but can't read, change or repeat it. TLS 1.3 only |
| Someone in between | Both people see the same six digits only if there is nobody. Every call asks them to compare |
| The keys | Live in a worker of their own and are never given to the page, stored or sent |
| How you speak | All sound packets have the same size, and nothing outside of the encryption says how loud you are. The safety window shows whether your browser really does it |
| Your room | With a background on, the camera's own picture never leaves the device: not while the background loads, not in a hidden tab, not after a crash. If the background can't work, the camera goes off |
| Your camera | A call without video never asks for it. If the page is loaded again, it stays off |
| Your face | Things to wear are put on by your own device. Where your face is never leaves it, and nothing is stored |
| Your files | Nothing is sent before the other person says yes. Names are cleaned, and files that can start a program come with a warning. A file is only ever saved, never opened |
| The page | A strict Content Security Policy: nothing from other sites, no inline code |

In the Android app also:

| What | How |
|---|---|
| The page | Every file comes from inside the app. Requests for anything else are refused, so the server can't hand out a changed page |
| Camera and microphone | Given to our own page only, and only after Android has asked you. If you close the small picture of a call, the call ends |
| Everything else on the phone | The app has no permission for it. It is not part of backups, and it switches off what Google's browser part would report |

[docs/PROTOCOL.md](docs/PROTOCOL.md) has every byte of it, and section 8 says what is **not** protected.

## How it is checked

- ML-KEM-1024 against the official NIST values, and against a second library. X25519 against RFC 7748.
- A recorded call, recomputed byte by byte by a separate program in another language.
- Every byte of the handshake and of a frame changed in turn: nothing changed is ever accepted.
- A server that damages, repeats and drops messages, and someone in between who holds the link.
- Whole calls in Chromium and Firefox, between separate networks behind routers.
- A person in front of a wall in a colour that nothing else has. The other side looks at every single picture:
  with a background on, that colour never shows up, whatever the test breaks.
- Files with lost pieces, and one of 900 MB across a change of keys: they arrive exactly as they were.
- The size of the sound packets, measured in Chromium and Firefox while someone speaks and is silent.

The Android app is built, signed and checked, but it has not run on a phone yet.
