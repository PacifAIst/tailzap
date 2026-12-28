<!-- Copyright (C) 2026 Manuel Herrador Muñoz
     SPDX-License-Identifier: AGPL-3.0-only -->

<p align="center"><img src="web/icon.svg" width="112" alt="A ginger cat's tail that ends in a lightning bolt"></p>

<h1 align="center">tailzap</h1>

<p align="center">
  <strong>Video calls for two.</strong><br>
  Send a link. They tap it. You see each other.<br><br>
  <a href="https://tailzap.com"><strong>tailzap.com</strong></a>
</p>

<p align="center">
  <a href="https://play.google.com/store/apps/details?id=io.github.pacifaist.tailzap"><img src="web/play/en.svg" alt="Get it on Google Play" height="60"></a>
</p>

<p align="center">
  <a href="https://whydonate.com/fundraising/support-100-free-open-source-github-repositories"><img src="assets/donate.png" alt="Donate" height="60"></a>
</p>

<p align="center"><img src="assets/screens.webp" width="828" alt="Eight phone screens: the first page with twelve squares and a button for each of the four languages, the link with a QR code that can be copied and saved, a call with a burst of 3D hearts, a man with a top hat, sunglasses and a gold chain on a drawn beach, a woman who picks a space background, the chat with a picture that has arrived, a call without video where only the logo shows, and the safety window with six digits"></p>

Full-screen video chat for two people who know each other, with 3D splashes, silly hats and drawn backgrounds. It runs in the browser, and there is an Android app too. No account. Everything goes straight from one device to the other, encrypted with keys that resist quantum computers and change every two minutes.

> [!IMPORTANT]
> This is an early version. It is tested in Chromium and Firefox, and between separate networks in a lab, and it runs on the first real Android phones. It has not been tried on an iPhone or in Safari yet, and nobody outside the project has reviewed the encryption.

## What keeps you safe

| | |
|---|---|
| **No server in between** | Picture, sound, messages and files go straight from one device to the other |
| **Locked twice** | Once by the browser, and again by tailzap inside of that |
| **Made to resist quantum computers** | Our keys come from X25519 *and* ML-KEM-1024. An attacker has to break both |
| **New keys every 2 minutes** | A stolen key opens about two minutes of the call. Old keys are erased. Without a new key, sending stops after 3 minutes |
| **The link is the key** | It holds 32 random bytes that browsers never send to a server |
| **Two people, never three** | A third person who opens your link is sent away before anything connects, and both of you are told |
| **Six digits to compare** | Every call asks for them. They are the same on both screens only if nobody is in between |
| **Files need a yes** | Nothing is sent before the other person accepts it. Files that can start a program come with a warning |
| **Your room stays yours** | With a background on, the real room never leaves your device. If something breaks, the camera goes off |
| **Your face stays yours** | Your own device finds it, to put the hat on. Nothing about it is stored or sent |
| **Sound that tells nothing** | All sound packets have the same size, so nobody can guess words from their length. The page measures whether your browser really does it |
| **TLS 1.3 only** | For the page and for the handshake |
| **Nothing from other sites** | No trackers, no ads, no outside code. The browser enforces that. The picture for a YouTube link comes through your own server, so YouTube doesn't learn who you are |
| **Nothing is stored** | No account, no log, no recording. Chat and files are gone when you leave |
| **A page that can't be swapped** | In the Android app, the whole page is inside the app. The server only does the handshake |

During a call, the lock in the corner shows which key is in use and when the next one comes. Tap it for everything else.

**What it can't hide:** as in any direct call, the other person learns your IP address, unless you use your own TURN server. The handshake server sees that two IP addresses wanted the same room, and which YouTube film a link in the chat leads to. It keeps neither. In a browser, you trust whoever serves the page, so host your own if that matters to you. A funny voice doesn't hide who you are.

[SECURITY.md](SECURITY.md) says how all of this is checked, and [docs/PROTOCOL.md](docs/PROTOCOL.md) describes every byte.

## What you get

- **A link or QR code** that connects two people, and no one else. You can copy and share both, the code as a picture. tailzap also scans such codes, with the camera or from a picture.
- **Four languages**, one tap each: English, Spanish, Japanese and Chinese. Everybody in a call sees their own.
- **Calls without video.** Then only the logo shows, and it shines when someone speaks. The camera is never touched.
- **Zap!** One button gently shakes the other person's screen. It needs 8 seconds to recharge.
- **Eight 3D splashes** with light, fire, confetti and sound that appear on both screens for two seconds. Double tap the picture for hearts.
- **Full screen** with one button. On a phone, a wide picture turns to the side.
- **A picture of the call** with one tap: both of you, and the splash. The other person is told.
- **Twelve things to wear**: hats, cat ears, glasses, a moustache, a gold chain and more. They follow your head.
- **Eight backgrounds**: a soft blur, under water, a beach, Jaén Cathedral, olive groves at sunset, snowy mountains, space and a party.
- **Four voices**: high, deep, robot and echo.
- **A chat with emoji and files** of up to 1 GB. Films and songs play right there, and links to YouTube come with their picture.
- **A call that repairs itself** when you walk out of the Wi-Fi. In our lab that takes about 6 seconds.
- **Your own TURN server**, if your network blocks direct calls or you want to hide your IP address. We tried [ExpressTURN](https://www.expressturn.com/), and it works: 1,000 GB a month for free, without a credit card.

## Your own server

It introduces the two people and serves the page. It fits into Cloudflare's free plan. You need a free Cloudflare account, [Node.js](https://nodejs.org) and [Rust](https://rustup.rs).

```sh
git clone https://github.com/PacifAIst/tailzap
cd tailzap
npx wrangler deploy
```

The first time, your browser asks you to sign in to Cloudflare, and the build takes a few minutes. Near the end, the terminal shows the address of your tailzap, such as `https://tailzap.your-name.workers.dev`. Open it in a browser, or type it into the Android app.

To update it later, run `git pull` and the same last command again. Your address stays the same.

`cargo xtask pack` makes a folder named `ready` that goes online with the same last command, but on a computer without Rust.

**With your own domain**, add these lines at the top of `wrangler.toml`, above the first `[`, and set `workers_dev = false`:

```toml
routes = [{ pattern = "call.example.com", custom_domain = true }]
```

Then open your domain in the Cloudflare dashboard, and under **SSL/TLS > Edge Certificates** set **Minimum TLS Version** to 1.3 and switch on **Always Use HTTPS**.

## The Android app

[Get it on Google Play](https://play.google.com/store/apps/details?id=io.github.pacifaist.tailzap), or build it yourself.

An APK of 2 MB for Android 10 and newer. It looks the same as in the browser, and people with the app and people without it can call each other. This is different:

- The whole page is inside the app, so no server can hand out a changed one.
- The call goes on while you look at another app, as a small picture in the corner. Close that picture, and you hang up.
- The other person's voice comes from the loudspeaker, or from your headset if you have one. A button changes that.
- Files go into `Download/tailzap`, and pictures of a call into `Pictures/tailzap`. To open a link, share the message with tailzap, paste the link, or scan its QR code.

```sh
cargo xtask web
SERVER=call.example.com android/build.sh
```

This needs the Android SDK and a JDK, and puts the APK into `android/out`. If you leave out `SERVER`, the app asks for the address of your server when it starts for the first time. Phones only accept an update that is signed with the same key, so read the top of [android/build.sh](android/build.sh) before you give the app to others.

The app has no permission to read your files, contacts, messages or place. [Its manifest](android/AndroidManifest.xml) says what it may do, and why.

## How it works

```
  A                      handshake server                      B
  | ---- sealed offer, first half of the key ----------------> |
  | <--- sealed answer, second half of the key --------------- |
  |                                                            |
  | <======= picture, sound, messages, files, new keys ======> |
                     directly, never through a server
```

- The handshake is sealed with a key from the link. The server passes it on, but can't read or change it.
- Every frame of sound and picture, every message and every piece of a file is encrypted in a worker that nothing else in the page can look into.
- Hats, backgrounds and voices become part of your picture and sound before they are encrypted.

## Good to know

- **Browsers:** Chrome and Edge 141, Firefox 117, Safari 15.4, or newer. Things to wear and backgrounds need Safari 16.4. The Android app uses a part of Android that updates by itself, Android System WebView, and needs version 141 of it.
- **Direct calls don't always work.** Some company and mobile networks block them, about 1 in 5. Then try mobile data or another Wi-Fi. A TURN server of your own on one side solves it too.

## Work on it

```sh
cargo xtask build              # the page and the server
npx wrangler dev               # try it on this computer, at http://localhost:8787
cargo test --workspace --exclude tz-signal
cd tests && npm ci && npm test # whole calls in real browsers
```

The network tests build two homes with routers on your computer. They need Linux, root and coturn, and are skipped without them.

Everything that the page says is in `crates/tz-web/src/words.rs`, one line for each text in its four languages. A text that isn't there doesn't compile.

| Folder | What is in it |
|---|---|
| `crates/tz-crypto` | The protocol: keys, rounds and frames. No browser, no network |
| `crates/tz-cipher` | The worker that holds the keys |
| `crates/tz-web` | The page |
| `crates/tz-fx` | The 3D splashes, the things to wear and the backgrounds |
| `crates/tz-face` | Finds your face and tells you from your room: three small networks by Google, and an engine for them |
| `crates/tz-voice` | The four voices |
| `crates/tz-signal` | The handshake server for Cloudflare |
| `crates/tz-wire` | What these parts say to each other |
| `web/places` | The drawings of the backgrounds |
| `android` | The Android app: one window, no libraries |
| `vectors` | Test values, and a second implementation in Python |

The people in the pictures don't exist. An AI made them for the tests.

## Licence

Copyright (C) 2026 **Manuel Herrador Muñoz**

tailzap is free software under the [AGPL-3.0](LICENSE). You may use, change and share it. If you run a changed version for others, you have to give them its source code under the same licence.

- **Other terms.** If that doesn't suit you, for example because you want to build tailzap into a product whose code stays closed, [ask me](https://github.com/PacifAIst) for another licence.
- **The name and the logo** are not part of the licence. A changed version needs its own. You may always say that it is based on tailzap.
- **Contributions** are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says how, and that you agree to a [short agreement](CLA.md). You keep your copyright.
- **Parts by other people**, such as the typefaces and Google's networks, are listed in [NOTICE](NOTICE) with their licences. Google Play and the Google Play logo are trademarks of Google LLC.

<p align="center">
  Made with ❤️ by Manuel Herrador Muñoz (PacifAIst)<br><br>
  <a href="https://whydonate.com/fundraising/support-100-free-open-source-github-repositories"><img src="assets/donate.png" alt="Donate" height="84"></a>
</p>
