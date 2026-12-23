# tailzap: build plan

**Status: plan, version 2, 23 December 2026. No product code yet.**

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
- Reconnecting mixes in a key from the last epoch, so only the same two devices can come back.
- A 6-digit security code, as in PostQPN, lets both people check by voice that nobody is in between.

## 3. Frames

`[clear bytes][ciphertext][tag 16][epoch 1][counter 4]`, 21 bytes extra per frame.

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
- In production, the `workers.dev` and preview addresses are switched off.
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
| Red hearts | Glossy hearts float up and burst |
| Clapping hands | Two hands clap three times, with sparks |
| OK hand | A hand makes the OK sign and bounces |
| Shining star | A gold star spins and throws light |
| Angry face | A red face grows, steams and shakes the screen |
| tailzap icon | Our icon flies across like lightning |
| Smiley | A yellow smiley rolls in and winks |
| Goodbye | A waving hand with "Bye!", then the hang-up button appears |

- Only the splash number travels, so it is instant and sharp on both screens.
- The models are our own designs, not copies of Apple, Google or TikTok ones.
- Each has a short sound that can be muted. One splash per second per person at most.
- Never more than 3 flashes per second, and a calm version when the phone asks for reduced motion.
- We still need the icon. Proposal: a cat's tail that ends in a lightning bolt.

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
- **Tracker:** Google's two small face models (Apache-2.0) run in Rust with `tract`. They load only when someone opens this tray, so the call itself still starts fast.
- **If phones are too slow:** track 15 times a second and smooth in between, then lower the picture to 540p. The last resort is Google's MediaPipe, which is bigger and not Rust.

## 8. Repository

```
crates/tz-crypto   key rounds, rotation, frames. No network, no clock
crates/tz-web      camera, WebRTC, QR, pop-up, settings, workers (WebAssembly)
crates/tz-fx       3D drawing with WebGL2: splashes and accessories
crates/tz-face     face tracking
crates/tz-signal   Cloudflare Worker and room
web/               index.html, style.css, icon, sounds, models
vectors/           test vectors
```

Main crates: `libcrux-ml-kem` 0.0.13 (its core code is formally verified), `x25519-dalek` 3.0, `chacha20poly1305` 0.11, `hkdf` 0.13, `sha2` 0.11, `zeroize` 1.9, `wasm-bindgen`, `web-sys` 0.3 (needs the `web_sys_unstable_apis` flag for frame encryption), `worker` 0.9, `qrcodegen` 1.8, `tract-tflite` 0.23. Needs Rust 1.91 or newer.

## 9. Build order

| Step | Build | Done when |
|---|---|---|
| 1 | `tz-crypto` | Rotation, wrong link, tampering and late-frame tests pass. ML-KEM-1024 matches the NIST vectors and a second library |
| 2 | `tz-signal` | Two clients swap sealed messages, a third is refused, a room expires, a TLS 1.2 client is refused |
| 3 | First call: link, QR, STUN, encrypted frames | Two computers on different networks hold a call. A wrong link shows a clear error |
| 4 | Rotation and reconnect | A 30-minute call rotates every 2 minutes without a freeze and survives a switch from Wi-Fi to mobile data |
| 5 | STUN pop-up, TURN fields, test button, relay only | The tick is remembered. A call works with direct connections blocked |
| 6 | Look, 8 splashes, floating text | Both screens show the same splash. 50 splashes in a row don't freeze the call |
| 7 | 12 face effects | Items stay in place when the head turns. At least 24 pictures per second on a mid-range phone |
| 8 | Phones, page hardening, README, SECURITY.md, deploy | Works on iPhone Safari and Android Chrome. VP9 battery use is measured against VP8 |

Later: file transfer, screen sharing, more effects, saving a short clip if both people agree.

## 10. Small things that will bite

- On a phone, switching to WhatsApp to send the link can pause A's page. It must rejoin the room by itself.
- Some apps open links in their own browser without camera access. Detect it and say "open in Safari or Chrome".
- With TLS 1.3 only, check that WhatsApp still shows a preview of the link.
- Read the secret from the address bar, then remove it.
- Run the 2-minute timer inside the worker, so a background tab can't delay it.
- "TikTok" describes the idea for us only. The name and logo never appear in the product or its ads.

## 11. Limits to state openly

- With STUN only, roughly 1 in 5 calls won't connect ([webrtcHacks](https://webrtchacks.com/usage-stats/) measured 22% needing a relay; the figure is several years old).
- Without a relay, each person can see the other's IP address.
- Users must trust the code the page serves. Open source helps, but can't prove what a server sends.
- Not audited.

## 12. Already tested (throwaway prototype, 23 December 2026)

Two pages in Chrome 159 on one machine, with a 720p test camera. Keys rotated every 2 s instead of every 120 s.

| Test | Result |
|---|---|
| 60 s of VP8 video, 29 rotations | No freeze, no lost frame |
| 40 s of VP9 video, 19 rotations | No freeze, no lost frame |
| VP8 with 3% packet loss and 40 to 60 ms delay each way | 3 runs of 60 s: one freeze of 0.25 s with rotation, two without. Every frame that arrived was decrypted |
| One rotation | About 8 ms locally, 0.2 to 0.3 s on the bad network (worst 1.6 s) |
| Encrypting or decrypting one frame | About 0.03 to 0.04 ms |
| Encryption code size | 113 KB compressed |
| Wrong link secret | Key exchange fails and no picture appears |
| TURN filled in on one side only | Call connects through the relay |
| VP8 with every byte encrypted | Browser mistakes about half the frames for key frames, hence section 3 |
| A simple drawing over the camera, switched on and off 10 times mid-call | No freeze, no lost frame |
| DTLS version between the two pages | 1.3 |
| Face models in Rust | Same numbers as Google's engine on a test pattern (largest difference 0.0001) |
| Face models in WebAssembly, on a server processor | 12 ms to follow a face, 8 ms to find one. 3.4 MB compressed with the models, before trimming |
| Rust room Worker | Compiles. Not yet run on Cloudflare |

Not tested yet: real phones, Firefox, Safari, two different networks, real faces, and any 3D drawing.
