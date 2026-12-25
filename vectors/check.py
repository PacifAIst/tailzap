# Copyright (C) 2026 Manuel Herrador Muñoz
# SPDX-License-Identifier: AGPL-3.0-only

"""Recomputes vectors/tailzap-v1.json from docs/PROTOCOL.md, without any code from the crates.

    pip install kyber-py cryptography pynacl
    python vectors/check.py
"""

import base64
import hashlib
import hmac
import json
import pathlib

from cryptography.hazmat.primitives.asymmetric.x25519 import X25519PrivateKey, X25519PublicKey
from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat
from kyber_py.ml_kem import ML_KEM_1024
from nacl.bindings import crypto_aead_xchacha20poly1305_ietf_encrypt as xchacha

V = json.loads((pathlib.Path(__file__).parent / "tailzap-v1.json").read_text())
un = bytes.fromhex


def number(n, size):
    return n.to_bytes(size, "little")


def sha(label, *parts):
    return hashlib.sha512(b"".join(number(len(p), 8) + p for p in (label, *parts))).digest()


def expand(key, label, context, size):
    out, block, n = b"", b"", 1
    while len(out) < size:
        block = hmac.digest(key, block + label + b"\0" + context + bytes([n]), "sha512")
        out, n = out + block, n + 1
    return out[:size]


def derive(salt, key, label, context, size):
    return expand(hmac.digest(salt, key, "sha512"), label, context, size)


def public(key):
    return key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)


def signal(key, nonce, count, text):
    return nonce + xchacha(number(count, 4) + text, None, nonce, key)


class Keys:
    """The keys of one epoch, seen from one side."""

    def __init__(self, n, root, direction):
        self.n, self.root, self.direction, self.counters = n, root, direction, {}

    def seal(self, stream, clear, text):
        key = expand(self.root, b"tailzap v1 frame", f"{self.direction} {stream}".encode(), 32)
        counter = self.counters.get(stream, 0)
        self.counters[stream] = counter + 1
        nonce = bytes(8) + number(counter, 4)
        sealed = ChaCha20Poly1305(key).encrypt(nonce, text[clear:], text[:clear])
        return text[:clear] + sealed + bytes([clear, self.n % 256]) + number(counter, 4)


def same(name, mine, theirs):
    assert mine == (un(theirs) if isinstance(mine, bytes) else theirs), f"{name} is different"


secret = un(V["link"]["secret"])
fragment = b"\x01" + secret + sha(b"tailzap v1 link check", b"\x01", secret)[:2]
same("fragment", base64.urlsafe_b64encode(fragment).rstrip(b"=").decode(), V["link"]["fragment"])
link = b"tailzap v1 link"
same("room", derive(link, secret, b"tailzap v1 room", b"", 16), V["link"]["room"])

random = iter(map(un, V["random"]))
b_to_a = derive(link, secret, b"tailzap v1 signal", b"b2a", 32)
same("hello", signal(b_to_a, next(random), 1, b"hello from B"), V["hello"])

root = derive(link, secret, b"tailzap v1 root 0", b"", 64)
transcript = sha(b"tailzap v1 start")
for side in "ab":
    transcript = sha(b"tailzap v1 bind", transcript, un(V["details"][side]))

a_keys = b_keys = None
frames = iter(V["frames"])
for n, wire in enumerate(V["rounds"]):
    header = lambda kind, n=n: bytes([kind]) + number(n, 4)
    wrap = lambda keys, text: keys.seal("round", 0, text) if keys else text

    a_x, seed, nonce = X25519PrivateKey.from_private_bytes(next(random)), next(random), next(random)
    a_ek, a_dk = ML_KEM_1024._keygen_internal(seed[:32], seed[32:])
    offer = sha(b"tailzap v1 commit", nonce)[:32] + public(a_x) + a_ek
    same("offer", wrap(a_keys, header(1) + offer), wire["offer"])

    b_x, message = X25519PrivateKey.from_private_bytes(next(random)), next(random)
    from_kem, ciphertext = ML_KEM_1024._encaps_internal(a_ek, message)
    assert ML_KEM_1024.decaps(a_dk, ciphertext) == from_kem
    from_x = b_x.exchange(X25519PublicKey.from_public_bytes(public(a_x)))
    answer = public(b_x) + ciphertext
    transcript = sha(b"tailzap v1 round", transcript, number(n, 4), offer, answer)
    root = derive(root, from_kem + from_x, b"tailzap v1 root", transcript, 64)
    proof = expand(root, b"tailzap v1 proof b", transcript, 32)
    same("answer", wrap(b_keys, header(2) + answer + proof), wire["answer"])

    proof = nonce + expand(root, b"tailzap v1 proof a", transcript + nonce, 32)
    same("proof", wrap(a_keys, header(3) + proof), wire["proof"])
    a_keys, b_keys = Keys(n + 1, root, "a2b"), Keys(n + 1, root, "b2a")
    same("done", wrap(b_keys, header(4)), wire["done"])

    if n == 0:
        label = b"tailzap v1 code"
        code = int.from_bytes(derive(label, transcript + nonce, label, b"", 8), "little") % 10**6
        same("code", f"{code // 1000:03} {code % 1000:03}", V["code"])
        b_to_a = expand(root, b"tailzap v1 call signal", b"b2a", 32)
    for _ in range(4):
        f = next(frames)
        assert f["key"] == n + 1 and f["from"] == "a"
        same("frame", a_keys.seal(f["stream"], f["clear"], un(f["plain"])), f["sealed"])

same("later", signal(b_to_a, next(random), 1, b"another route from B"), V["later"])
assert next(random, None) is None and next(frames, None) is None
print("OK: every byte of tailzap-v1.json follows from the written protocol")
