<p align="center"><img src="web/icon.svg" width="112" alt="A ginger cat's tail that ends in a lightning bolt"></p>

<h1 align="center">tailzap</h1>

<p align="center">
  <strong>Video calls for two.</strong><br>
  Send a link. They tap it. You see each other.
</p>

<p align="center"><img src="assets/screens.webp" width="828" alt="Five phone screens: the first page with a cat's tail, the link with its QR code, a call with a big 3D heart, someone who puts on a crown, heart glasses, a moustache and a bow tie, and the security code"></p>

Full-screen video chat for two people who know each other, with 3D splashes and silly hats. It runs in the browser: no app, no account. Picture, sound and messages go straight from one browser to the other, encrypted with keys that resist quantum computers too and change every two minutes.

> [!IMPORTANT]
> This is an early version. It is tested in Chromium and Firefox, and between separate networks in a lab. It has not been tried in Safari or on real phones yet, and nobody outside the project has reviewed the encryption.

## What you get

- **A link or QR code** that connects two people, and no one else.
- **Eight 3D splashes** with sound that appear on both screens. Double tap the picture for hearts.
- **Twelve things to wear**: hats, cat ears, glasses, a moustache, a gold chain and more. They follow your head, and you both see them.
- **Short messages** that float over the picture.
- **A call that repairs itself** when you walk out of the Wi-Fi. In our lab that takes about 6 seconds.
- **Your own TURN server**, if your network blocks direct calls or you want to hide your IP address.
- **A security code**: six digits that tell you both whether someone is in between.

## Put your own online

It fits into Cloudflare's free plan. You need a free Cloudflare account, [Node.js](https://nodejs.org) and [Rust](https://rustup.rs).

```sh
git clone https://github.com/PacifAIst/tailzap
cd tailzap
npx wrangler deploy
```

The first time, your browser asks you to sign in to Cloudflare, and the build takes a few minutes. At the end, the terminal shows the address of your tailzap.

`cargo xtask pack` makes a folder named `ready` that goes online with the same last command, but on a computer without Rust.

**With your own domain**, add these lines at the top of `wrangler.toml`, above the first `[`, and set `workers_dev = false`:

```toml
routes = [{ pattern = "call.example.com", custom_domain = true }]
```

Then open your domain in the Cloudflare dashboard, and under **SSL/TLS > Edge Certificates** set **Minimum TLS Version** to 1.3 and switch on **Always Use HTTPS**.

## How it works

```
  A                      handshake server                      B
  | ---- sealed offer, first half of the key ----------------> |
  | <--- sealed answer, second half of the key --------------- |
  |                                                            |
  | <============ picture, sound, messages, new keys ========> |
                     directly, never through a server
```

- The link holds 32 random bytes after the `#`, a part that browsers never send to a server.
- Both browsers agree on a key with X25519 and ML-KEM-1024. An attacker would have to break both.
- Every frame of sound and picture is encrypted with it, inside the encryption that WebRTC already has.
- The handshake server sees two IP addresses in the same room. It can't read anything and keeps no log.
- For the things to wear, your own device finds your face. The hat becomes part of your picture before it is encrypted. Nothing about your face is stored or sent.

[docs/PROTOCOL.md](docs/PROTOCOL.md) describes every byte, and [SECURITY.md](SECURITY.md) says what is checked and what is not protected.

## Good to know

- **Browsers:** Chrome and Edge 141, Firefox 117, Safari 15.4, or newer. The things to wear need Safari 16.4.
- **Direct calls don't always work.** Some company and mobile networks block them. tailzap says so, and a TURN server on one side solves it.
- **You trust whoever serves the page.** That is true for every web app. If it matters to you, host your own.

## Work on it

```sh
cargo xtask build              # the page and the server
npx wrangler dev               # try it on this computer, at http://localhost:8787
cargo test --workspace --exclude tz-signal
cd tests && npm ci && npm test # whole calls in real browsers
```

The network tests build two homes with routers on your computer. They need Linux, root and coturn, and are skipped without them.

| Folder | What is in it |
|---|---|
| `crates/tz-crypto` | The protocol: keys, rounds and frames. No browser, no network |
| `crates/tz-cipher` | The worker that holds the keys |
| `crates/tz-web` | The page |
| `crates/tz-fx` | The 3D splashes and the things to wear, made of clay shapes instead of model files |
| `crates/tz-face` | Finds your face and follows it: two small networks by Google, and an engine for them |
| `crates/tz-signal` | The handshake server for Cloudflare |
| `crates/tz-wire` | What these parts say to each other |
| `vectors` | Test values, and a second implementation in Python |

## Licence

[AGPL-3.0](LICENSE). If you run a changed version for others, you have to share your changes. The typefaces in `web/fonts` are under the SIL Open Font License, and the [face networks](crates/tz-face/models) by Google under the Apache License 2.0.
