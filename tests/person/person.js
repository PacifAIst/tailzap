// Runs in the browser: a made-up person in front of the camera. The face is the average of many, with
// painted skin, eyes, brows and lips. It moves on command, so a test knows where the head really is.
"use strict";
(() => {
  const EYES = [
    [33, 7, 163, 144, 145, 153, 154, 155, 133, 173, 157, 158, 159, 160, 161, 246],
    [263, 249, 390, 373, 374, 380, 381, 382, 362, 398, 384, 385, 386, 387, 388, 466],
  ];
  const BROWS = [
    [70, 63, 105, 66, 107, 55, 65, 52, 53, 46],
    [300, 293, 334, 296, 336, 285, 295, 282, 283, 276],
  ];
  const LIPS = [61, 146, 91, 181, 84, 17, 314, 405, 321, 375, 291, 409, 270, 269, 267, 0, 37, 39, 40, 185];
  const MOUTH = [78, 95, 88, 178, 87, 14, 317, 402, 318, 324, 308, 415, 310, 311, 312, 13, 82, 81, 80, 191];

  /** Points, places on the skin, and triangles. */
  function read(text) {
    const face = { points: [], skin: [], triangles: [] };
    for (const line of text.split("\n")) {
      const [kind, ...rest] = line.trim().split(/\s+/);
      if (kind === "v") face.points.push(rest.map(Number));
      if (kind === "vt") face.skin.push(rest.map(Number));
      if (kind === "f") face.triangles.push(rest.map((corner) => corner.split("/").map((n) => n - 1)));
    }
    return face;
  }

  /** Paints the skin. */
  function paint(face, look) {
    const size = 1024;
    const canvas = Object.assign(document.createElement("canvas"), { width: size, height: size });
    const pen = canvas.getContext("2d");
    const places = new Map(face.triangles.flat().map(([point, skin]) => [point, face.skin[skin]]));
    const at = (point) => [places.get(point)[0] * size, (1 - places.get(point)[1]) * size];
    const middle = ([a, b], [c, d]) => [(a + c) / 2, (b + d) / 2];
    const around = (points) => {
      const corners = points.map(at);
      pen.beginPath();
      pen.moveTo(...middle(corners.at(-1), corners[0]));
      corners.forEach((corner, n) => {
        pen.quadraticCurveTo(...corner, ...middle(corner, corners[(n + 1) % corners.length]));
      });
      pen.closePath();
    };
    const spot = (point, radius, color) => {
      const [x, y] = at(point);
      const soft = pen.createRadialGradient(x, y, 0, x, y, radius);
      soft.addColorStop(0, color);
      soft.addColorStop(1, "rgba(0, 0, 0, 0)");
      pen.fillStyle = soft;
      pen.fillRect(x - radius, y - radius, 2 * radius, 2 * radius);
    };
    const disc = (x, y, radius, color) => {
      pen.fillStyle = color;
      pen.beginPath();
      pen.arc(x, y, radius, 0, 7);
      pen.fill();
    };
    pen.fillStyle = look.skin;
    pen.fillRect(0, 0, size, size);
    for (const point of [205, 425]) spot(point, 110, "rgba(214, 84, 74, .3)");
    for (const point of [130, 359, 133, 362, 145, 374]) spot(point, 46, "rgba(90, 40, 30, .26)");
    for (const point of [129, 358]) spot(point, 34, "rgba(110, 50, 40, .35)");
    for (const point of [98, 327]) spot(point, 13, "rgba(40, 14, 10, .85)");
    for (const eye of EYES) {
      const corners = eye.map(at);
      const [xs, ys] = [corners.map(([x]) => x), corners.map(([, y]) => y)];
      const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
      const [x, y, radius] = [(left + right) / 2, (top + bottom) / 2, (right - left) * 0.235];
      pen.save();
      around(eye);
      pen.fillStyle = "#f3efec";
      pen.fill();
      pen.clip();
      disc(x, y, radius, look.eyes);
      disc(x, y, radius * 0.45, "#050505");
      disc(x + radius * 0.35, y - radius * 0.4, radius * 0.17, "#fff");
      pen.fillStyle = "rgba(40, 20, 20, .35)";
      pen.fillRect(left, top, right - left, (bottom - top) * 0.28);
      pen.restore();
      around(eye);
      pen.lineWidth = 5;
      pen.strokeStyle = "rgba(38, 18, 14, .92)";
      pen.stroke();
    }
    for (const [points, color] of [...BROWS.map((brow) => [brow, look.hair]), [LIPS, look.lips], [MOUTH, "#46100f"]]) {
      around(points);
      pen.fillStyle = color;
      pen.fill();
    }
    return canvas;
  }

  // Matrices with their columns one after the other.
  const times = (a, b) =>
    Array.from({ length: 16 }, (_, at) => [0, 1, 2, 3].reduce((sum, k) => sum + a[k * 4 + (at % 4)] * b[(at & 12) + k], 0));
  const move = (x, y, z) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1];
  const scale = (x, y, z) => [x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0, 0, 0, 0, 1];
  const turn = (axis, degrees) => {
    const [s, c] = [Math.sin((degrees * Math.PI) / 180), Math.cos((degrees * Math.PI) / 180)];
    if (axis === "x") return [1, 0, 0, 0, 0, c, s, 0, 0, -s, c, 0, 0, 0, 0, 1];
    if (axis === "y") return [c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 0, 0, 0, 1];
    return [c, s, 0, 0, -s, c, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  };
  const rgb = (color) => color.match(/\w\w/g).map((two) => parseInt(two, 16) / 255);

  const CORNERS = `#version 300 es
    uniform mat4 view, pose;
    layout(location = 0) in vec3 place;
    layout(location = 1) in vec3 up;
    layout(location = 2) in vec2 skin;
    out vec3 facing;
    out vec2 on;
    void main() {
      vec3 a = pose[0].xyz, b = pose[1].xyz, c = pose[2].xyz;
      facing = mat3(cross(b, c), cross(c, a), cross(a, b)) * up;
      on = skin;
      gl_Position = view * pose * vec4(place, 1.0);
    }`;
  const COLORS = `#version 300 es
    precision highp float;
    uniform sampler2D painted;
    uniform vec3 color;
    uniform bool skin;
    in vec3 facing;
    in vec2 on;
    out vec4 pixel;
    void main() {
      vec3 n = normalize(facing);
      vec3 c = pow(skin ? texture(painted, on).rgb : color, vec3(2.2));
      float lamp = max(dot(n, normalize(vec3(-0.45, 0.75, 0.8))), 0.0);
      float room = 0.5 + 0.5 * dot(n, normalize(vec3(0.8, 0.1, 0.6)));
      c *= vec3(1.25, 1.17, 1.05) * lamp + vec3(0.27, 0.3, 0.36) * room + 0.16;
      pixel = vec4(pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);
    }`;

  /** Returns a function that draws the person on a canvas. Angles are in degrees, lengths in centimetres. */
  function person(canvas, text, look) {
    look = { skin: "#d9a184", eyes: "#4a2d18", hair: "#3a2318", lips: "#b4544f", shirt: "#2f7a5d", wall: "#b4c4cc", ...look };
    const face = read(text);
    const gl = canvas.getContext("webgl2", { preserveDrawingBuffer: true });
    const program = gl.createProgram();
    for (const [kind, source] of [[gl.VERTEX_SHADER, CORNERS], [gl.FRAGMENT_SHADER, COLORS]]) {
      const shader = gl.createShader(kind);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    gl.useProgram(program);
    const set = (name) => gl.getUniformLocation(program, name);
    const keep = (points, ups, skins, triangles) => {
      const corners = gl.createVertexArray();
      gl.bindVertexArray(corners);
      [[points, 3], [ups, 3], [skins, 2]].forEach(([numbers, size], at) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
        gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(numbers), gl.STATIC_DRAW);
        gl.enableVertexAttribArray(at);
        gl.vertexAttribPointer(at, size, gl.FLOAT, false, 0, 0);
      });
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(triangles), gl.STATIC_DRAW);
      return [corners, triangles.length];
    };

    const ups = face.points.map(() => [0, 0, 0]);
    for (const triangle of face.triangles) {
      const [a, b, c] = triangle.map(([point]) => face.points[point]);
      const [u, w] = [b.map((n, at) => n - a[at]), c.map((n, at) => n - a[at])];
      const up = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
      for (const [point] of triangle) up.forEach((n, at) => (ups[point][at] += n));
    }
    const corners = face.triangles.flat();
    const front = keep(
      corners.flatMap(([point]) => face.points[point]),
      corners.flatMap(([point]) => ups[point]),
      corners.flatMap(([, skin]) => face.skin[skin]),
      corners.map((_, at) => at),
    );
    const [across, down] = [32, 20];
    const [round, squares] = [[], []];
    for (let y = 0; y <= down; y++) {
      for (let x = 0; x <= across; x++) {
        const [a, b] = [(x / across) * 2 * Math.PI, (y / down) * Math.PI];
        round.push(Math.sin(b) * Math.cos(a), Math.cos(b), -Math.sin(b) * Math.sin(a));
        const at = y * (across + 1) + x;
        if (x < across && y < down) squares.push(at, at + across + 1, at + 1, at + 1, at + across + 1, at + across + 2);
      }
    }
    const ball = keep(round, round, Array((round.length / 3) * 2).fill(0), squares);

    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, paint(face, look));
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.enable(gl.DEPTH_TEST);

    return ({ yaw = 0, pitch = 0, roll = 0, x = 0, y = 0, far = 45, gone = false } = {}) => {
      const { width, height } = canvas;
      const zoom = 0.816 * Math.max(width, height);
      const [near, end] = [5, 300];
      gl.viewport(0, 0, width, height);
      gl.clearColor(...rgb(look.wall), 1);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      if (gone) return;
      const depth = [(end + near) / (near - end), (2 * end * near) / (near - end)];
      const view = [(2 * zoom) / width, 0, 0, 0, 0, (2 * zoom) / height, 0, 0, 0, 0, depth[0], -1, 0, 0, depth[1], 0];
      gl.uniformMatrix4fv(set("view"), false, view);
      const put = ([corners, count], pose, color) => {
        gl.uniformMatrix4fv(set("pose"), false, pose);
        gl.uniform1i(set("skin"), color ? 0 : 1);
        gl.uniform3fv(set("color"), rgb(color ?? "#ffffff"));
        gl.bindVertexArray(corners);
        gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0);
      };
      const place = move(x, y, -far);
      const head = times(place, times(turn("z", roll), times(turn("y", yaw), turn("x", pitch))));
      const body = times(place, times(turn("z", roll * 0.3), turn("y", yaw * 0.3)));
      const egg = (of, at, radii, color) => put(ball, times(of, times(move(...at), scale(...radii))), color);
      put(front, head);
      egg(head, [0, 2.9, -6], [7.9, 9.6, 7], look.hair);
      egg(head, [0, 8.9, -1.6], [7.4, 3.7, 6.2], look.hair);
      egg(head, [0, -1.2, -3.2], [7.3, 7.6, 4.6], look.skin);
      for (const side of [-1, 1]) egg(head, [side * 8.1, 1.2, -3.1], [0.9, 3.1, 1.9], look.skin);
      egg(body, [0, -13, -4], [5.6, 9.5, 5.4], look.skin);
      egg(body, [0, -32.5, -6], [25, 15, 10], look.shirt);
    };
  }

  /** Puts the person in front of the camera. `window.pose` says how; a function of the seconds may too. */
  window.standIn = (text, look, size) => {
    const ask = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
    navigator.mediaDevices.getUserMedia = async (wish) => {
      const stream = await ask(wish);
      if (!wish.video) return stream;
      for (const track of stream.getVideoTracks()) {
        track.stop();
        stream.removeTrack(track);
      }
      const canvas = Object.assign(document.createElement("canvas"), size);
      const draw = person(canvas, text, look);
      const camera = canvas.captureStream().getVideoTracks()[0];
      const step = () => {
        if (camera.readyState === "ended") return;
        draw(typeof window.pose === "function" ? window.pose(performance.now() / 1000) : window.pose);
        setTimeout(step, 40);
      };
      step();
      stream.addTrack(camera);
      return stream;
    };
  };
})();
