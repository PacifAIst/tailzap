<!-- Copyright (C) 2026 Manuel Herrador Muñoz
     SPDX-License-Identifier: AGPL-3.0-only -->

# The tailzap protocol, version 1

This is every byte that tailzap adds on top of WebRTC. `crates/tz-crypto` implements it, and
`vectors/check.py` recomputes a recorded call from this text alone, with other libraries.

It follows the key pump of [PostQPN](https://github.com/PacifAIst/postqpn). Nobody outside the project
has reviewed it.

## 1. Words and notation

- **A** is the person who was in the room first, normally the one who made the link. **B** came second.
- `x ‖ y` puts two byte strings one after the other. All numbers are little-endian.
- `H(label, p1, p2, …)` is SHA-512 over the label and all parts, each with its length (8 bytes) in front.
- `Expand(key, label, context, n)` is HKDF-Expand with SHA-512. Its info is `label ‖ 00 ‖ context`, and its
  output has `n` bytes.
- `Derive(salt, key, label, context, n)` is HKDF-Extract with that salt, then `Expand`.
- Directions are the texts `a2b` and `b2a`.

## 2. The link

```
https://tailzap.example/#<fragment>
fragment = base64url( 01 ‖ S ‖ check )            47 characters, no padding
S        = 32 random bytes
check    = first 2 bytes of H("tailzap v1 link check", 01, S)
```

Browsers never send the part after `#` to a server. The page moves it out of the address bar at once.

```
room   = Derive("tailzap v1 link", S, "tailzap v1 room", "", 16)
root_0 = Derive("tailzap v1 link", S, "tailzap v1 root 0", "", 64)
```

`room`, as 32 hexadecimal digits, is the only value made from S that the handshake server sees.

## 3. Letters through the handshake server

Each letter is sealed with XChaCha20-Poly1305 and a random nonce:

```
letter = nonce 24 ‖ Seal(key, nonce, count 4 ‖ text)
```

`count` starts at 1 and goes up. The receiver refuses a count that isn't higher than the last one, so the
server can't repeat a letter.

| When | Key of one direction |
|---|---|
| Until the first key round is complete | `Derive("tailzap v1 link", S, "tailzap v1 signal", direction, 32)` |
| After that | `Expand(root_1, "tailzap v1 call signal", direction, 32)` |

As soon as a side has read one letter with the second key, it refuses all letters with the first one. From
then on the link is worth nothing: only the two browsers in the call can write letters.

The text of a letter is `kind 1`, then each part with its length (4 bytes) in front:

| Kind | Parts | Meaning |
|---|---|---|
| 1 | number (4 bytes), SDP, key message | A's offer or B's answer. An answer carries the number of its offer |
| 2 | ICE candidate as JSON | One more address |
| 3 | key message | The rest of the first key round |
| 4 | none | B asks A to look for a new way |
| 5 | none | A's first letter with the second key |

## 4. Key rounds

Round 0 gives the first key and travels in letters. Every later round replaces the key and travels through
the call's own data channel. `n` is the number of the current key, 0 before the first.

```
A -> B  OFFER   01 ‖ n 4 ‖ commit 32 ‖ X25519 key of A 32 ‖ ML-KEM-1024 key 1568
B -> A  ANSWER  02 ‖ n 4 ‖ X25519 key of B 32 ‖ ML-KEM-1024 ciphertext 1568 ‖ proof_B 32
A -> B  PROOF   03 ‖ n 4 ‖ nonce 32 ‖ proof_A 32                     B now uses key n+1
B -> A  DONE    04 ‖ n 4                                             A now uses key n+1
```

`nonce` is 32 random bytes and `commit` the first 32 bytes of `H("tailzap v1 commit", nonce)`. Both sides
make new X25519 and ML-KEM keys for every round.

The transcript `T` ties everything together. It starts before round 0:

```
T   = H("tailzap v1 start")
T   = H("tailzap v1 bind", T, SDP of A)
T   = H("tailzap v1 bind", T, SDP of B)
```

In every round:

```
T        = H("tailzap v1 round", T, n, OFFER without its first 5 bytes, both public values of ANSWER)
root_n+1 = Derive(root_n, ML-KEM secret ‖ X25519 secret, "tailzap v1 root", T, 64)
proof_B  = Expand(root_n+1, "tailzap v1 proof b", T, 32)
proof_A  = Expand(root_n+1, "tailzap v1 proof a", T ‖ nonce, 32)
```

- An attacker has to break both X25519 and ML-KEM-1024 in round 0, and also know the link.
- Each root depends on the one before, so whoever misses one round can't come back in a later one.
- The SDP texts contain the fingerprints of the WebRTC connection. If someone in between replaces them, the
  proofs don't match.
- X25519 with ML-KEM-1024 is not one of the standard pairs. That is why every public value goes into `T`.

**Rules**

- Each side accepts one OFFER or ANSWER per round. A second one is refused.
- B uses key n+1 only after a valid PROOF. A uses it as soon as anything sealed with it arrives, which is DONE
  or a frame.
- If a proof is wrong, all keys are erased and the call ends. There is no second try with less security.
- An X25519 result of zero and an invalid ML-KEM key are refused.
- A starts a round when its key is 120 s old. A key that is 180 s old no longer encrypts sound, picture,
  messages or files, only key rounds.
- After a switch, the old key opens late frames for 10 s. Then it is erased.
- From round 1 on, key messages are sealed like frames, in the stream `round`.

## 5. Frames

```
[ clear bytes ][ ciphertext ][ tag 16 ][ number of clear bytes 1 ][ n mod 256, 1 ][ counter 4 ]
```

- The cipher is ChaCha20-Poly1305 with the key `Expand(root_n, "tailzap v1 frame", direction ‖ " " ‖ stream, 32)`.
- The streams are `audio`, `video`, `data`, `file` and `round`. Each has its own counter, which starts at 0.
- The nonce is eight zero bytes and the counter.
- The clear bytes can be read, but not changed: they are the associated data.
- The receiver keeps a window of 1,024 counters per stream and refuses a frame that it has seen before.

In a browser, this has to be in the way of every line of a call before anything else happens to that line. Some
versions of Chromium let the frames pass untouched for good if it comes any later.

There are no clear bytes in Opus sound, VP9 pictures, messages and files. Browsers cut VP8 frames into packets by
looking at their first bytes, so 10 bytes of a VP8 key frame and 3 bytes of the others stay readable. They
tell the kind of frame and the size of the picture.

**Sizes.** Normally a loud moment gives larger sound packets than a quiet one, and a number outside of the
encryption, the RTP header extension `ssrc-audio-level`, says how loud it is. Whole phrases have been guessed
from that. So each side changes the SDP that it has received before it uses it: it adds `cbr=1` to the
settings of Opus, which makes all packets the same size, and removes that extension. The page then weighs the
packets once a second, and says in the safety window whether the browser really does it. The size of a picture
still tells how much of it moves.

## 6. The data channels

Both sides open the same two channels, so nobody has to announce them.

**Channel 0, `tailzap`.** The first byte is 0 for a key message and 1 for a sealed message (stream `data`). A
message starts with its kind:

| Kind | Content |
|---|---|
| 1 | Goodbye |
| 2 | Text in UTF-8, 8,000 bytes at most |
| 3 | One byte: 1 if the microphone is on, plus 2 if the camera is on. Every second, and after every change |
| 4 | One byte: the number of a splash, 0 to 7 |
| 5 | A zap. The receiver ignores it if the last one is less than 7 s old |
| 6 | A file is offered: `id 4 ‖ size 8 ‖ name in UTF-8` |
| 7 | The receiver wants it: `id 4 ‖ from 8`. Everything from that place on, 0 for all of it |
| 8 | The receiver has everything before a place: `id 4 ‖ upto 8` |
| 9 | No, or not any more: `id 4`. Both sides can say this |
| 10 | The sender has taken a picture of the call |
| 11 | The picture for a YouTube link in an earlier message: `name of the film 11 ‖ length 2 ‖ title in UTF-8 ‖ JPEG`, with 24 KiB of JPEG at most. The receiver ignores it if there is no such link, and makes the address of the film itself |

Unknown kinds are ignored, so that newer versions can add some.

**Channel 1, `files`.** Every message is one sealed piece of a file (stream `file`): `id 4 ‖ at 8 ‖ bytes`, with
32,768 bytes at most.

- Files of A have even numbers, files of B odd ones. A file has 1 GiB at most.
- No piece leaves before the other side has said that it wants the file.
- The receiver only takes the piece that comes next. If one is missing, it asks for the rest from there. If
  nothing has come for a second, it asks again.
- The sender is never more than 2 MiB ahead of what the receiver has confirmed.
- A file that has arrived completely is the same as the one that was sent, because every piece is
  authenticated and has to be in its place.
- Names are cleaned by the receiver: no folders, no invisible characters, and none that turn the text around.

## 7. The security code

```
code = first 8 bytes of Derive("tailzap v1 code", T_1 ‖ nonce, "tailzap v1 code", "", 8), mod 1,000,000
```

`T_1` is the transcript after round 0. Both people see the code as `042 917` and can compare it by voice.

Someone who holds the link could sit in between and run one handshake with each side. The two codes are then
different, except for one try in a million. That someone can't search for a match: A commits to the nonce
before B answers, and reveals it only afterwards. The page stops after 8 failed handshakes.

## 8. What this does not protect

- **The page itself.** Whoever serves the page could serve a changed one. If that worries you, host your own, or
  use the Android app, which has the whole page inside.
- **A lost link.** Until the first key round is complete, whoever holds the link can be the second person. The
  security code shows that, a call without comparing it does not.
- **Who calls whom.** The server sees two IP addresses in the same room. Without "Relay only", each side also
  learns the other one's address.
- **How much is sent.** Someone who watches the network sees when a call takes place, and about how large a
  picture or a file is.
- **What the other person does.** They can record the call and keep your files, like in any other call. tailzap
  says so when they use its button for a picture of the call, but not when they use the one of their phone.
- **Which film you link to.** When you send a link to YouTube, your page asks your tailzap server for its
  picture, and the server asks YouTube. So the server sees the name of the film, and YouTube sees the server.
  The other person's page asks nobody.
- **Erasing.** Keys are overwritten when they are no longer needed, but a browser may have moved copies around
  in memory.
