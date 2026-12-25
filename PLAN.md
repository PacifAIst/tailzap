<!-- Copyright (C) 2026 Manuel Herrador Muñoz
     SPDX-License-Identifier: AGPL-3.0-only -->

# tailzap: build plan

**Status, 25 December 2026: everything below is built and online, and calls work between real Android phones and browsers. Open: iPhones, battery use, and a review of the encryption by somebody else.**

A mini TikTok for two: one-to-one video chat in the browser and as an Android app, with 3D splashes, face effects, backgrounds, voices and files. A opens the page and shares a link or QR code. B opens it and the video connects directly between them. In the browser there is nothing to install, and nobody needs an account. On top of WebRTC's own encryption we add a post-quantum layer whose keys change every 2 minutes.

## 1. Decisions

| Topic | Decision |
|---|---|
| Language | Rust everywhere, including the face tracker and the voices. The only JavaScript is the generated loader and tiny start files. The Android window is about 1,000 lines of Java |
| Connection | Direct, using STUN (`stun.cloudflare.com:3478`) |
| TURN | Optional and empty by default. Anyone can fill in their own server |
| Key exchange | X25519 + ML-KEM-1024, mixed with the secret in the link |
| Encryption | ChaCha20-Poly1305 on every audio and video frame |
| Key rotation | Every 120 s. Without a new key after 180 s, sending stops and the page reconnects |
| TLS | 1.3 only for the page and the handshake |
| Handshake | One Cloudflare Worker with one Durable Object per room, on the free plan |
| Splashes | Both browsers draw them. Only the splash number is sent |
| Face effects and backgrounds | Drawn on the speaker's own camera picture before it is encrypted. With a background on, the real room never leaves the device |
| Voices | Made in the browser's sound thread, before the sound is encrypted |
| Files | Up to 1 GB, over a channel of their own, sealed piece by piece, only after a yes |
| Sound packets | All the same size, so that nobody can guess words from their length |
| Android app | A window around the same page. All files of the page are inside the app |
| Donations | A button on the first and the last page, in the safety window and in the README |
| Starting point | The key pump from PostQPN (`docs/PROTOCOL.md`, sections 4, 9 and 10), rewritten in Rust |
| Licence | AGPL-3.0-only |

**WireGuard is not needed.** Browsers can't open the raw UDP sockets or network interfaces it requires. In PostQPN, WireGuard carries the packets and the pump feeds it keys. Here WebRTC carries the packets and the pump feeds our frame encryption.

**We write the protocol, not the maths.** X25519 and ML-KEM come from existing libraries and are never hand-written.

## 2. Keys

This is the idea. The exact bytes are in [docs/PROTOCOL.md](docs/PROTOCOL.md).

```
S        32 random bytes, only in the link after '#'
room_id  = HKDF(S, "tailzap v1 room")      the only value made from S that the Worker sees
k_sig    = HKDF(S, "tailzap v1 signal")    seals every handshake message, one key per direction
root_0   = HKDF(S, "tailzap v1 root 0")
```

Each round turns `root_n` into `root_n+1`. Round 0 travels with the handshake. Later rounds use the call's own data channel.

| Message | Content | Size |
|---|---|---|
| A to B: PK | commit to nonce, X25519 key, ML-KEM key | 1,632 B |
| B to A: CT | X25519 key, ML-KEM ciphertext, confirmation | 1,632 B |
| A to B: ACK | nonce, confirmation | 64 B |
| B to A: DONE | empty | 0 B |

```
th_n+1   = SHA-512(th_n | n | PK | X25519 key of B | ML-KEM ciphertext)
root_n+1 = HKDF-SHA-512(salt = root_n, key = ss_mlkem | ss_x25519, info = "tailzap v1 root" | th_n+1)
```

- Round 0 also hashes both SDP texts, which ties our keys to this WebRTC connection.
- X25519 with ML-KEM-1024 is not one of the standard TLS pairs (RFC 10024 pairs X25519 with ML-KEM-768). That is why every key and ciphertext goes into the hash.
- B switches after a valid ACK. A switches after DONE. The old key stays 10 s for late frames and is then erased.
- Each epoch has separate keys per direction for audio, video and data.
- No frame leaves before round 0 is complete. There is no mode without the post-quantum layer.
- Reconnecting needs the keys of the running call, so only the same two browsers can come back.
- A 6-digit security code, as in PostQPN, lets both people check by voice that nobody is in between.

## 3. Frames

`[clear bytes][ciphertext][tag 16][number of clear bytes 1][epoch 1][counter 4]`, 22 bytes extra per frame.

- **Audio (Opus) and VP9 video:** every byte is encrypted. VP9 is the first choice.
- **VP8 as fallback:** the first 10 bytes of key frames and 3 bytes of other frames stay readable. They reveal the frame type and picture size, not the picture.
- **Data (key rounds, splashes, text) and files:** sealed the same way, with keys of their own.
- The code runs in a browser worker through `RTCRtpScriptTransform`: Chrome and Edge 141+, Firefox 117+, Safari 15.4+. Older browsers get an "update your browser" page.
- **No way around:** Chromium up to version 158 lets the frames of a line pass untouched for good if the encryption isn't there in the very moment in which the line is made. So sound and picture get it together, before anything else, and `encodedInsertableStreams` tells Chromium to hold back every frame without it.

## 4. Handshake Worker

- `GET /r/<room_id>` opens a WebSocket to that room.
- A room holds two people. A third gets "room is full" before anything connects, and the two are told that someone tried.
- `GET /film/<name>` fetches the title and the small picture of a YouTube film, so that nobody's browser has to ask YouTube. It answers only our own page.
- It forwards sealed messages up to 16 KB and can't read them. Nothing is logged or stored.
- Idle rooms sleep, so they don't use up the free plan's daily time. Unused rooms expire after 24 h.
- It stays connected during the call only to allow a reconnect.

## 5. TLS 1.3 and page hardening

| Part | What we do |
|---|---|
| Page and handshake | Cloudflare settings: Minimum TLS 1.3, Always Use HTTPS, HSTS. These are domain settings, so they need our own domain (free plan is enough) |
| Worker | Refuses a handshake unless `tls_version()` is `TLSv1.3`. This protects the handshake even before we buy the domain |
| Video (DTLS, not TLS) | The browser picks the version. After connecting, the page reads it and shows it in a security panel. Chrome 159 already uses DTLS 1.3 |
| Our own layer | Encrypts everything again, whatever DTLS version the browser picked |

- No files from other sites. A strict Content Security Policy allows only our own files and WebAssembly.
- Only our page may use the camera and microphone, and other sites can't embed it.
- Preview addresses are switched off. With your own domain, switch off the `workers.dev` address too.
- Every browser that can run tailzap supports TLS 1.3, so nobody is lost.

## 6. Direct calls and settings

Nothing stands between the start button and the link. A pop-up about direct calls did for a while, but it scared people more than it helped them.

- The page "Extremely post-quantum privacy features" says at its end that about 1 in 5 calls can't connect, and what helps: mobile data, another Wi-Fi, or a TURN server of your own.
- If a call doesn't connect within 30 s, the last page says so in one sentence, and leads to the settings.

| Setting | Default |
|---|---|
| STUN address | `stun:stun.cloudflare.com:3478` |
| TURN address (`turn:` or `turns:`) | empty |
| TURN username and password | empty |
| Test TURN button | shows "works" or "no answer" within 5 s |
| Relay only (hides your IP address from the other person) | off, needs TURN |
| Remember on this device | off |

One person filling in TURN is normally enough. If the other person's network blocks UDP, they need to fill it in too, with a `turns:` address. The TURN password is never sent to our Worker.

## 7. The fun part

**Look**

- The other person fills the screen in vertical format. You are in a small corner window. Tap it to swap.
- Fun is on the right: zap, splashes, things to wear, backgrounds, voices. The call itself is at the bottom: chat, microphone, camera, flip, hang up.
- Double tap on the video sends hearts.
- One button uses the whole screen. There the buttons hide after 3 seconds, and a phone turns to the side for a wide picture.
- One button saves a picture of the call with both people and the splash. The other person is told.
- Messages float over the video and fade. The chat panel keeps them until the call ends, with 150 emoji and files. Films and songs play inside of it, one at a time, and links to YouTube come with their picture.
- Behind everything, our logo as a watermark in zigzag.
- "Start without video" shows only the logo, which shines when someone speaks.
- No public rooms and no random matching. Only people with the link can join.

**A) Eight 3D splashes of 2 seconds**

| Splash | What happens |
|---|---|
| Red hearts | A big heart beats, and with every beat it throws out small ones |
| Clapping hands | Two hands clap five times. Every clap sends out a ring, stars and confetti |
| OK hand | A hand turns, makes the OK sign and gets a shining ring |
| Shining star | A gold star spins, stops and bursts into light |
| Angry face | A red face swells and shakes while flames and smoke come out of it |
| tailzap icon | The tail swings up, and its bolt strikes with real lightning |
| Smiley | A yellow smiley falls in, bounces and laughs until tears fly |
| Goodbye | A hand waves, and hearts and confetti fly away |

- Then everything is gone. The tray closes as soon as one is chosen.
- Only the splash number travels, so it is instant and sharp on both screens.
- The figures are our own designs, not copies of Apple, Google or TikTok ones. The browser makes them from soft shapes when the call starts, so there are no model files.
- Each has a short sound, made by the browser's synthesizer. One switch turns all of them off.
- At most three splashes per second per person. They move on every device, because nobody sees one without a tap. A switch shows them as still pictures, and on devices that ask for less movement a zap is only a nudge.
- The icon is a cat's tail that ends in a lightning bolt.

**B) Twelve face effects that stay on**

| Place | Items |
|---|---|
| Head | hat, crown, cat ears, devil horns, halo |
| Eyes | sunglasses, heart glasses |
| Face | moustache, cat whiskers, rosy cheeks |
| Neck | gold chain, bow tie |

- One item per place, so they combine: hat, sunglasses and gold chain at once.
- They follow the head, and the parts behind it are hidden.
- The other person sees exactly what you see, even on a weak phone.
- The face is found on your own device. No face data is sent or stored.
- The gold chain hangs from an estimated point under the chin, because the tracker stops there.
- **Tracker:** Google's two small face models (Apache-2.0) run in Rust. We wrote a small engine for them instead of using `tract`: it gives the same numbers, is three times as fast, and the whole tracker is 1.3 MB instead of 3.4 MB. It loads only when someone opens this tray, so the call itself still starts fast.
- While you look at another tab, the plain camera picture goes out, because browsers stop drawing in the background.
- **If phones are too slow:** lower the picture to 540p, then track every second picture and fill in between.

**C) Zap**

The other screen gently shakes for a moment, with a flash, a short sound and a buzz on phones. The button needs 8 seconds to recharge, and the other side counts too. If they look at another tab, its title calls them back. For people who asked their device for less movement, nothing shakes.

**D) Eight backgrounds:** soft blur, under water, beach, Jaén Cathedral, olive groves, snowy mountains, space, party

- Google's small network for this (Apache-2.0, 249 KB) runs in the engine that we already have for faces.
- The drawings are our own, and parts of them move: waves, snow, stars, lights.
- The last background is on again in the next call, before the camera is.
- In a hidden tab, the picture stands still instead of showing the room. If something breaks, the camera goes off and the page says why.

**E) Four voices:** high, deep, robot, echo

If a phone stops the sound thread, the own voice comes back after a few seconds, and the page says so. A voice is for fun: it doesn't hide who you are.

**F) Android app**

- Android 10 and newer. The window takes every file of the page from inside the app and refuses everything else. Only the handshake goes to the server.
- The address of the server can be built in. Otherwise the app asks for it once, or takes it from the first link.
- A call goes on while the person looks at another app, in a small picture in the corner. Closing that picture hangs up.
- Google Play doesn't like links to donation pages outside of its own payments. For the store, a version without the button may be necessary.

## 8. Repository

```
crates/tz-crypto   the protocol: keys, rounds, frames. No network, no clock
crates/tz-cipher   the browser worker that holds the keys
crates/tz-web      the page: camera, WebRTC, QR, languages, settings, sounds
crates/tz-fx       drawing with WebGL2: splashes, things to wear, backgrounds
crates/tz-signal   Cloudflare Worker and room
crates/tz-wire     what these parts say to each other
crates/tz-face     looks at the camera picture, in a browser worker of its own
crates/tz-voice    the four voices
web/               index.html, tailzap.css, icon, fonts, backgrounds
android/           the Android app
xtask/             the build
vectors/           test values, and a second implementation in Python
tests/             whole calls in real browsers and between separate networks
```

Main crates: `libcrux-ml-kem` 0.0.13 (its core code is formally verified), `x25519-dalek` 3.0, `chacha20poly1305` 0.11, `hkdf` 0.13, `sha2` 0.11, `zeroize` 1.9, `wasm-bindgen`, `web-sys` 0.3 (needs the `web_sys_unstable_apis` flag for frame encryption), `worker` 0.9, `qrcodegen` 1.8 and `quircs` 0.10 for QR codes. Built with Rust 1.97.

## 9. Build order

| Step | Build | Done when | State |
|---|---|---|---|
| 1 | `tz-crypto` | Rotation, wrong link, tampering and late-frame tests pass. ML-KEM-1024 matches the NIST vectors and a second library | Done |
| 2 | `tz-signal` | Two clients swap sealed messages, a third is refused, a room expires, a TLS 1.2 client is refused | Done, in Cloudflare's runtime on one computer |
| 3 | First call: link, QR, STUN, encrypted frames | Two computers on different networks hold a call. A wrong link shows a clear error | Done, between two networks behind routers in a lab |
| 4 | Rotation and reconnect | A 30-minute call rotates every 2 minutes without a freeze and survives a switch from Wi-Fi to mobile data | Done |
| 5 | TURN fields, test button, relay only | A call works with direct connections blocked | Done |
| 6 | Look, 8 splashes, floating text | Both screens show the same splash. 50 splashes in a row don't freeze the call | Done |
| 7 | 12 face effects | Items stay in place when the head turns. At least 24 pictures per second on a mid-range phone | Built. Items stay in place. The speed on phones is still to be measured |
| 8 | Phones, page hardening, README, SECURITY.md, deploy | Works on iPhone Safari and Android Chrome. VP9 battery use is measured against VP8 | Online. Open: iPhone, battery |
| 9 | Start without video, zap, backgrounds, voices, chat panel, files | With a background on, no picture ever shows the room. Files arrive exactly as they were. Every voice has the right pitch on the other side | Done |
| 10 | Android app | Installs and starts on Android 10 and 16, and holds a call with a browser | Done on emulated phones with Android 16 and 17. Open: Android 10, and more real phones |
| 11 | Louder voice in the app, whole screen, picture of the call, YouTube, films and songs in the chat, new splashes | A phone with its music at zero still plays the other person | Done |
| 12 | Four languages, QR codes that are scanned, copied and shared, a smaller start page, no pop-up | One tap changes every text. Nobody has to scroll on the start page, on any usual screen and in any language | Done |

Later: screen sharing, more effects, saving a short clip if both people agree.

## 10. Small things that will bite

- On a phone, switching to WhatsApp to send the link can pause A's page. It takes its place in the room again when A comes back. Built, but still to be tried on phones.
- Some apps open links in their own browser without camera access. The page then says "open it in Safari or Chrome" and offers the link to copy. Built, but still to be tried on phones.
- With TLS 1.3 only, check that WhatsApp still shows a preview of the link.
- "TikTok" describes the idea for us only. The name and logo never appear in the product.

## 11. Limits to state openly

- With STUN only, roughly 1 in 5 calls won't connect ([webrtcHacks](https://webrtchacks.com/usage-stats/) measured 22% needing a relay; the figure is several years old).
- Without a relay, each person can see the other's IP address.
- Users must trust the code the page serves. Open source helps, but can't prove what a server sends.
- Not audited.

## 12. Test results

On one Linux server without a graphics card, 24 December 2026. Chromium 159 with a made-up camera at 720p, unless noted.

| Test | Result |
|---|---|
| Call of 31 minutes with a changed voice, a file of 5 MB and a zap every 5 minutes | 16 keys, 37,200 frames each way, no freeze, nothing lost, all files the same |
| Two homes behind routers, STUN only | Connected 0.4 s after the second person joins |
| Wi-Fi to mobile data in the middle of a call | Picture back after 5.6 to 6.2 s, same security code |
| Router unplugged and plugged in again | Picture back 1.3 to 7.1 s after plugging in |
| Networks that block direct calls | Explained after 30 s. A TURN server on one side is enough |
| 50 splashes in 16 s | No freeze |
| Firefox 162 with Chromium 159, both ways round | Works, VP9, same code, DTLS 1.3 |
| Browser that skips the decryption | Gets every frame, shows none |
| Chrome 141, 149, 158 and 159 | Works. Until this was tested, the picture of someone who joined with 158 or older went around our encryption, and the other side didn't show it |
| A link to YouTube | Both see its picture. Neither browser asks anybody but our server, which passes nothing on about them |
| Recorded call, recomputed in Python from the protocol text | Same bytes |
| Size of the page and its programs | 380 KB compressed. Backgrounds add 260 KB, things to wear 1.4 MB and voices 16 KB, each only when someone wants it |

Things to wear, on a made-up 3D head whose true position is known:

| Test | Result |
|---|---|
| Both networks, compared with Google's own engine | Largest difference below 0.0001 |
| Head turns by 32°, tilts and moves | Items are 2 to 3 mm from the right place on average, 6 mm at most |
| Head shakes 1.6 times a second | 4 mm at most |
| Time to follow a face, in a worker, on this server's processor | 4 ms. Finding one takes 3.5 ms |
| Work for the page itself, per picture at 720p | About 6 ms, plus drawing on the graphics card |
| Firefox and Chromium | Both work |
| Call of 12 minutes with a change of clothes every 10 seconds | No freeze, and memory does not grow |

Backgrounds, with portraits of people who don't exist, in front of a wall in a colour that nothing else has:

| Test | Result |
|---|---|
| The network, compared with Google's own engine | Same to 6 digits |
| All 8 backgrounds | Hide the wall, and leave the face as it is |
| Every single picture that the other side gets: from the first one, while backgrounds, hats and the camera change, in a hidden tab, and in the next call | Never any wall |
| The network doesn't load, the worker crashes, the graphics card is taken away | The camera goes off or everything is made again. Never any wall |
| Time per picture in a worker, on this server's processor | 10 ms, and 14 ms together with something to wear |

Files, sound and the rest:

| Test | Result |
|---|---|
| File of 900 MB during a call | 70 s on one computer, same content, the call goes on at 30 pictures per second, the page uses less than 400 MB of memory |
| The same across a change of keys | Same content |
| One piece in 12 gets lost | Same content |
| Voices, measured on the other side with a voice of 180 Hz | High 284 Hz, deep 126 Hz, robot 100 Hz, echo goes on in the pauses |
| Sound packets while someone speaks and is silent | 182 bytes each in Chromium, 103 in Firefox, always the same |
| Zaps from someone who plays with the clock | The other side ignores them |
| Everything new between Firefox 162 and Chromium 159 | Works. This server has no sound card, so Firefox stops the changed voice here, and the page goes back to the own one |

Android app:

| Test | Result |
|---|---|
| Links, addresses and files of the page | 203 checks on a computer |
| The page with files from inside, and a server that only does the handshake | Works, in Chromium |
| Calls between the app on an emulated Android 17, with web views 145 and 149, and a browser | Picture and sound both ways: with a link from another app, with a pasted link, and when the app starts the call |
| How loud the voice comes out of the phone | The keys at the side change it by more than 4 dB, down to silence. A phone with its music at zero starts at 45 %, and is at zero again after the call |
| Picture of the call, whole screen, back key | It lies in the phone's gallery. The phone turns and hides its bars, and the back key ends that first |
| The package | 2.2 MB, signed. The manifest asks for the camera, the microphone and nothing private |

Not tested yet: Safari, most real phones, their loudspeakers and headsets, and the battery.
