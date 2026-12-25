<!-- Copyright (C) 2026 Manuel Herrador Muñoz
     SPDX-License-Identifier: AGPL-3.0-only -->

# Security

tailzap is young, and nobody outside the project has reviewed it. Please don't bet your safety on it yet.

## Report a problem

Please don't open a public issue. Use **Security > Report a vulnerability** on GitHub, which only the
maintainers can read.

## What is protected, and how

| What | How |
|---|---|
| Sound, picture, messages, files | Encrypted from device to device with keys that change every 2 minutes. Reading them takes breaking X25519 *and* ML-KEM-1024, and the browser's own DTLS underneath |
| No way around | The browser holds back every frame of sound and picture that has not gone through this encryption, from the first moment of a call on |
| The handshake | Sealed with a key from the link. The server carries it but can't read, change or repeat it. TLS 1.3 only |
| Someone in between | Both people see the same six digits only if there is nobody. Every call asks them to compare |
| The keys | Live in a worker of their own and are never given to the page, stored or sent |
| How you speak | All sound packets have the same size, and nothing outside of the encryption says how loud you are. The safety window shows whether your browser really does it |
| Who is in the call | The server lets two people into a room. A third one is sent away before any connection is made, and the other two are told. During a call the link opens nothing any more: the keys come from the call itself |
| Your room | With a background on, the camera's own picture never leaves the device: not while the background loads, not in a hidden tab, not after a crash. If the background can't work, the camera goes off |
| Your camera | A call without video never asks for it. If the page is loaded again, it stays off |
| Your face | Things to wear are put on by your own device. Where your face is never leaves it, and nothing is stored |
| Your files | Nothing is sent before the other person says yes. Names are cleaned, and files that can start a program come with a warning. A file is only ever saved or played, never opened |
| Links to YouTube | The picture comes from your own tailzap server, which asks YouTube without saying who you are. The other person gets it from you, encrypted, and their device asks nobody |
| QR codes | Read on your own device, with the camera or from a picture. The camera goes off as soon as a code is found, the window is closed, or you look at something else |
| Pictures of the call | They are made on your device and saved there. The other person is told. Nobody can prevent a photo of a screen, so this is a courtesy and not a protection |
| The page | A strict Content Security Policy: nothing from other sites, no inline code |

In the Android app also:

| What | How |
|---|---|
| The page | Every file comes from inside the app. Requests for anything else are refused, so the server can't hand out a changed page. The one exception is the picture for a YouTube link, which can't be anything but a picture |
| Your clipboard | The app looks into it only when you press "Paste the link", and Android tells you |
| Pictures of QR codes | Whoever has one can join your call. Android gives it only to the app that you pick, and tailzap forgets it the next time it starts |
| Camera and microphone | Given to our own page only, and only after Android has asked you. If you close the small picture of a call, the call ends |
| Everything else on the phone | The app has no permission for it. It is not part of backups, and it switches off what Google's browser part would report |

[docs/PROTOCOL.md](docs/PROTOCOL.md) has every byte of it, and section 8 says what is **not** protected.

## How it is checked

- ML-KEM-1024 against the official NIST values, and against a second library. X25519 against RFC 7748.
- A recorded call, recomputed byte by byte by a separate program in another language.
- Every byte of the handshake and of a frame changed in turn: nothing changed is ever accepted.
- A server that damages, repeats and drops messages, and someone in between who holds the link.
- Whole calls in Chromium and Firefox, between separate networks behind routers. Every change is also tested in
  Chrome 141, the oldest version that can do this, and in 149.
- The real Android app on an emulated phone, in calls with a browser: picture, sound, how loud it comes out of the
  phone, the keys at its side, links, QR codes and the whole screen.
- A person in front of a wall in a colour that nothing else has. The other side looks at every single picture:
  with a background on, that colour never shows up, whatever the test breaks.
- Files with lost pieces, and one of 900 MB across a change of keys: they arrive exactly as they were.
- The size of the sound packets, measured in Chromium and Firefox while someone speaks and is silent.

The Android app has run on very few real phones so far. Loudspeakers, headsets and cameras are different on every
one of them, so please tell us what doesn't work on yours.

## Faults that we have repaired

- **24 December 2026, all versions before that day.** If the person who joined a call had Chrome, Edge or Android's
  web view up to version 158, their picture left the device without our layer of encryption, with nothing but the
  browser's own DTLS around it. The other side throws such pictures away, so nobody saw anything. Sound, messages and
  files were not affected. The cause: these browsers let frames pass around an encryption that isn't there in the
  very moment in which a call comes into being, and they don't say so. Ours came a few thousandths of a second too
  late for the picture. Now it's there from the start, and the browser may not let anything pass without it.
