# tailzap: build plan

**Status, 24 December 2026: steps 1 to 7 are built and tested on computers. Next come real phones and the first deploy (step 8).**

A mini TikTok for two: one-to-one video chat in the browser, with 3D splashes and face effects. A opens the page and shares a link or QR code. B opens it and the video connects directly between them. There is nothing to install and no account. On top of WebRTC's own encryption we add a post-quantum layer whose keys change every 2 minutes.

## 1. Decisions

| Topic | Decision |
|---|---|
| Language | Rust everywhere, including the face tracker. The only JavaScript is the generated loader and tiny worker start files |
| Connection | Direct, using STUN (`stun.cloudflare.com:3478`) |
| TURN | Optional and empty by default. Anyone can fill in their own server |
| Key exchange | X25519 + ML-KEM-1024, mixed with the secret in the link |
| Encryption | ChaCha20-Poly1305 on every audio and video frame |
| Key rotation | Every 120 s. Without a new key after 180 s, sending stops and the page reconnects |
| TLS | 1.3 only for the page and the handshake |
| Handshake | One Cloudflare Worker with one Durable Object per room, on the free plan |
| Splashes | Both browsers draw them. Only the splash number is sent |
| Face effects | Drawn on the speaker's own camera picture before it is encrypted |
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
- **Data (key rounds, splashes, text):** sealed the same way, with the data key.
- The code runs in a browser worker through `RTCRtpScriptTransform`: Chrome and Edge 141+, Firefox 117+, Safari 15.4+. Older browsers get an "update your browser" page.

## 4. Handshake Worker

- `GET /r/<room_id>` opens a WebSocket to that room.
- A room holds two people. A third gets "room is full".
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

## 6. STUN pop-up and settings

> **Direct calls only**
>
> tailzap connects the two of you directly, with no server in the middle. Some networks block that, and about 1 in 5 calls won't connect. If yours doesn't, try mobile data or another Wi-Fi, or add your own TURN server.
>
> ☐ Don't show this again
>
> [Add my server] [OK]

- A sees it before creating the first link. B never sees it before joining, so answering stays instant.
- The tick is remembered on that device. The pop-up is also skipped when a TURN server is filled in.
- If a call fails to connect within 10 s, a short message offers the same options, even with the tick.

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
- Round buttons on the right: splashes, face effects, mute, flip camera, hang up.
- Double tap on the video sends hearts.
- Short text messages float over the video and fade.
- No public rooms and no random matching. Only people with the link can join.

**A) Eight 3D splashes, about 2 seconds each**

| Splash | What happens |
|---|---|
| Red hearts | A big heart beats twice while small ones rise |
| Clapping hands | Two hands clap five times, with stars |
| OK hand | A hand turns, makes the OK sign and nods |
| Shining star | A gold star spins, stops and shines |
| Angry face | A red face swells and shakes until steam comes out |
| tailzap icon | The tail swings up and its bolt strikes |
| Smiley | A yellow smiley falls in, bounces and giggles |
| Goodbye | A hand waves |

- Only the splash number travels, so it is instant and sharp on both screens.
- The figures are our own designs, not copies of Apple, Google or TikTok ones. The browser makes them from soft shapes when the call starts, so there are no model files.
- Each has a short sound, made by the browser's synthesizer. One switch turns all of them off.
- At most three splashes per second per person. For people who asked their device for less movement, the figures stand still.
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

## 8. Repository

```
crates/tz-crypto   the protocol: keys, rounds, frames. No network, no clock
crates/tz-cipher   the browser worker that holds the keys
crates/tz-web      the page: camera, WebRTC, QR, pop-up, settings, sounds
crates/tz-fx       3D drawing with WebGL2: splashes and things to wear
crates/tz-signal   Cloudflare Worker and room
crates/tz-wire     what these parts say to each other
crates/tz-face     face tracking, in a browser worker of its own
web/               index.html, tailzap.css, icon, fonts
xtask/             the build
vectors/           test values, and a second implementation in Python
tests/             whole calls in real browsers and between separate networks
```

Main crates: `libcrux-ml-kem` 0.0.13 (its core code is formally verified), `x25519-dalek` 3.0, `chacha20poly1305` 0.11, `hkdf` 0.13, `sha2` 0.11, `zeroize` 1.9, `wasm-bindgen`, `web-sys` 0.3 (needs the `web_sys_unstable_apis` flag for frame encryption), `worker` 0.9, `qrcodegen` 1.8. Built with Rust 1.97.

## 9. Build order

| Step | Build | Done when | State |
|---|---|---|---|
| 1 | `tz-crypto` | Rotation, wrong link, tampering and late-frame tests pass. ML-KEM-1024 matches the NIST vectors and a second library | Done |
| 2 | `tz-signal` | Two clients swap sealed messages, a third is refused, a room expires, a TLS 1.2 client is refused | Done, in Cloudflare's runtime on one computer |
| 3 | First call: link, QR, STUN, encrypted frames | Two computers on different networks hold a call. A wrong link shows a clear error | Done, between two networks behind routers in a lab |
| 4 | Rotation and reconnect | A 30-minute call rotates every 2 minutes without a freeze and survives a switch from Wi-Fi to mobile data | Done |
| 5 | STUN pop-up, TURN fields, test button, relay only | The tick is remembered. A call works with direct connections blocked | Done |
| 6 | Look, 8 splashes, floating text | Both screens show the same splash. 50 splashes in a row don't freeze the call | Done |
| 7 | 12 face effects | Items stay in place when the head turns. At least 24 pictures per second on a mid-range phone | Built. Items stay in place. The speed on phones is still to be measured |
| 8 | Phones, page hardening, README, SECURITY.md, deploy | Works on iPhone Safari and Android Chrome. VP9 battery use is measured against VP8 | Open: phones, first deploy, battery |

Later: file transfer, screen sharing, more effects, saving a short clip if both people agree.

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
| Call of 31 minutes | 16 keys, 37,186 frames each way, no freeze, nothing lost, memory stays at 3 MB |
| Two homes behind routers, STUN only | Connected 0.4 s after the second person joins |
| Wi-Fi to mobile data in the middle of a call | Picture back after 5.6 to 6.2 s, same security code |
| Router unplugged and plugged in again | Picture back 1.3 to 7.1 s after plugging in |
| Networks that block direct calls | Explained after 30 s. A TURN server on one side is enough |
| 50 splashes in 16 s | No freeze |
| Firefox 162 with Chromium 159, both ways round | Works, VP9, same code, DTLS 1.3 |
| Browser that skips the decryption | Gets every frame, shows none |
| Recorded call, recomputed in Python from the protocol text | Same bytes |
| Size of the page's programs | 300 KB compressed. The face tracker adds 1.3 MB, but only when someone wants it |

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

Not tested yet: Safari, real phones, real cameras and faces, and a live address on Cloudflare.
