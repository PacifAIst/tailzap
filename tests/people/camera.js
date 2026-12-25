// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

// Holds a photo in front of the camera. `window.pose` says how: how far it is moved, as a part of the
// height of the picture, how large it is, and how far it is turned, in degrees. A function of the seconds
// may say it too. `window.wall` is the colour of everything around the photo.
(() => {
  window.standIn = (photo, size) => {
    const bytes = Uint8Array.from(atob(photo), (letter) => letter.charCodeAt(0));
    const person = createImageBitmap(new Blob([bytes], { type: "image/jpeg" }));
    const ask = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
    navigator.mediaDevices.getUserMedia = async (wish) => {
      const stream = await ask(wish);
      if (!wish.video) return stream;
      for (const track of stream.getVideoTracks()) {
        track.stop();
        stream.removeTrack(track);
      }
      const canvas = Object.assign(document.createElement("canvas"), size);
      const pen = canvas.getContext("2d");
      const camera = canvas.captureStream().getVideoTracks()[0];
      const image = await person;
      const step = () => {
        if (camera.readyState === "ended") return;
        const { width, height } = canvas;
        const now = performance.now() / 1000;
        const { x = 0, y = 0, large = 1, turn = 0, gone = false } = (typeof window.pose === "function" ? window.pose(now) : window.pose) ?? {};
        pen.setTransform(1, 0, 0, 1, 0, 0);
        pen.fillStyle = window.wall ?? "#8a8f98";
        pen.fillRect(0, 0, width, height);
        if (!gone) {
          pen.translate(width / 2 + x * height, height / 2 + y * height);
          pen.rotate((turn * Math.PI) / 180);
          // Large enough to fill the picture.
          const scale = (Math.max(width / image.width, height / image.height) * large);
          pen.scale(scale, scale);
          pen.drawImage(image, -image.width / 2, -image.height / 2);
        }
        // One point that always changes, because browsers leave out pictures that are all the same.
        pen.setTransform(1, 0, 0, 1, 0, 0);
        pen.fillStyle = `hsl(${(now * 90) % 360} 50% 50%)`;
        pen.fillRect(0, 0, 1, 1);
        setTimeout(step, 1000 / 30);
      };
      step();
      stream.addTrack(camera);
      return stream;
    };
  };
})();
