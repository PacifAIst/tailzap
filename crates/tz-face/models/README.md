<!-- Copyright (C) 2026 Manuel Herrador Muñoz
     SPDX-License-Identifier: AGPL-3.0-only -->

# The three networks

They belong to [MediaPipe](https://github.com/google-ai-edge/mediapipe), Copyright 2020 The MediaPipe Authors, under the [Apache License 2.0](LICENSE). They are Google's own files, unchanged, from two npm packages.

| File here | What it does | File there | SHA-256 |
|---|---|---|---|
| `detect.tflite` | Finds a face | `face_detection_short_range.tflite` in `@mediapipe/face_mesh` 0.4.1633559619 | `3bc182eb9f33925d9e58b5c8d59308a760f4adea8f282370e428c51212c26633` |
| `landmark.tflite` | Follows it | `face_landmark.tflite` in the same package | `c603fa6149219a3e9487dc9abd7a0c24474c77263273d24868378cdf40aa26d1` |
| `person.tflite` | Tells a person from the room | `selfie_segmentation.tflite` in `@mediapipe/selfie_segmentation` 0.1.1675465747 | `8d13b7fae74af625c641226813616a2117bd6bca19eb3b75574621fc08557f27` |

The page loads them only when someone wants to wear something or picks a background. They run on the person's own device.

`src/average.rs` has 50 points of MediaPipe's average face, under the same licence.
