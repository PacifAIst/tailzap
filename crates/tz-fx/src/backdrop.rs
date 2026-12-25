// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! What can be behind a person.
//!
//! Every place is a drawing in `web/places`, and something in front of it that moves. The drawings
//! are 1900 by 1778 units large. Their most important part is in the middle, so that they fit behind
//! high and wide pictures.

use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    CanvasRenderingContext2d, HtmlCanvasElement, HtmlImageElement, WebGl2RenderingContext as Gl,
    WebGlFramebuffer, WebGlProgram, WebGlTexture, WebGlUniformLocation,
};

use crate::painter::link;
use crate::portrait::WHOLE;

/// Something to put behind a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Backdrop {
    /// The real room, out of focus.
    Blur,
    /// Under water, with bubbles.
    Water,
    /// A beach, with waves.
    Beach,
    /// The cathedral of Jaén, with birds.
    Cathedral,
    /// The olive groves around it, at sunset.
    Olives,
    /// A cabin in the snow.
    Snow,
    /// Space, with stars.
    Space,
    /// A party, with beams of light and confetti.
    Party,
}

impl Backdrop {
    /// All of them, in the order of their numbers.
    pub const ALL: [Self; 8] = [
        Self::Blur,
        Self::Water,
        Self::Beach,
        Self::Cathedral,
        Self::Olives,
        Self::Snow,
        Self::Space,
        Self::Party,
    ];

    /// The backdrop with this number.
    #[must_use]
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }

    /// The file with its drawing.
    #[must_use]
    pub fn drawing(self) -> Option<&'static str> {
        Some(match self {
            Self::Blur => return None,
            Self::Water => "places/water.svg",
            Self::Beach => "places/beach.svg",
            Self::Cathedral => "places/jaen.svg",
            Self::Olives => "places/olives.svg",
            Self::Snow => "places/snow.svg",
            Self::Space => "places/space.svg",
            Self::Party => "places/party.svg",
        })
    }

    /// The colour of `behind`, in GLSL.
    fn moves(self) -> &'static str {
        match self {
            Self::Blur => BLUR,
            Self::Water => WATER,
            Self::Beach => BEACH,
            Self::Cathedral | Self::Olives => BIRDS,
            Self::Snow => SNOW,
            Self::Space => SPACE,
            Self::Party => PARTY,
        }
    }
}

/// The size of the drawings, and of the part in their middle that should always show.
const DRAWN: [f32; 2] = [1900.0, 1778.0];
const NEEDED: [f32; 2] = [1000.0, 1050.0];
/// Where the needed part starts, from the top.
const ABOVE: f32 = 380.0;
/// Drawings don't need to be sharper than this.
const SHARP: u32 = 1_280;

/// How many points the mask has along each side.
pub(crate) const MASK: i32 = 256;

/// The part of a drawing that fills a picture of this shape: left, top, width and height.
fn part(aspect: f32) -> [f32; 4] {
    let wide = NEEDED[0].max(NEEDED[1] * aspect).min(DRAWN[0]);
    let high = (wide / aspect).min(DRAWN[1]);
    let wide = high * aspect;
    let top = ABOVE * (DRAWN[1] - high) / (DRAWN[1] - NEEDED[1]);
    [(DRAWN[0] - wide) / 2.0, top, wide, high]
}

/// What all of them have in common. `at` goes from 0 to 1 and `p` is the same place in units of the
/// drawing. Both count from the top left.
const START: &str = r"#version 300 es
precision highp float;
uniform sampler2D camera, mask, still;
uniform vec4 part;
uniform float t;
in vec2 at;
out vec4 pixel;

float hash(float n) { return fract(sin(n * 127.1) * 43758.5453); }
vec2 hash2(vec2 p) { return fract(sin(vec2(dot(p, vec2(127.1, 311.7)), dot(p, vec2(269.5, 183.3)))) * 43758.5453); }

// The mask is coarse. Neighbours that look the same belong together, so hair and shoulders get the
// edge that they have in the picture.
float person() {
    float rough = texture(mask, at).r;
    if (rough < 0.02 || rough > 0.98) return step(0.5, rough);
    vec3 own = texture(camera, at).rgb;
    vec2 sum = vec2(0.0);
    for (int y = -2; y <= 2; y++) for (int x = -2; x <= 2; x++) {
        vec2 near = at + vec2(x, y) / 300.0;
        vec3 off = texture(camera, near).rgb - own;
        float same = exp(-dot(off, off) * 40.0 - float(x * x + y * y) * 0.14);
        sum += vec2(texture(mask, near).r, 1.0) * same;
    }
    return smoothstep(0.32, 0.8, sum.x / sum.y);
}
";

const END: &str = r"
void main() {
    float here = person();
    vec3 c = texture(camera, at).rgb;
    if (here < 1.0) c = mix(behind(part.xy + at * part.zw), c, here);
    pixel = vec4(c, 1.0);
}";

const BLUR: &str = r"
vec3 behind(vec2 p) {
    vec4 soft = texture(still, at);
    return soft.rgb / max(soft.a, 0.004);
}";

const WATER: &str = r"
float light(vec2 q) {
    float sum = 0.0;
    for (int i = 0; i < 4; i++) {
        float n = float(i);
        q += vec2(sin(q.y * 1.3 + t * 0.7 + n * 1.7), cos(q.x * 1.2 - t * 0.6 + n * 2.3)) * 0.7;
        sum += abs(sin(q.x) + cos(q.y));
    }
    return pow(max(1.0 - sum * 0.21, 0.0), 2.0);
}
vec3 behind(vec2 p) {
    vec2 sway = vec2(sin(p.y * 0.012 + t * 1.1), cos(p.x * 0.01 + t * 0.9)) * 0.0035;
    vec3 c = texture(still, at + sway).rgb;
    float deep = p.y / 1778.0;
    c += vec3(0.75, 1.0, 1.0) * light(p * vec2(0.012, 0.02)) * mix(0.55, 0.16, smoothstep(0.0, 0.7, deep));
    for (int i = 0; i < 16; i++) {
        float n = float(i), size = 7.0 + 15.0 * hash(n + 3.0);
        float up = fract(hash(n) + t * (0.035 + 0.03 * hash(n + 9.0)));
        vec2 off = p - vec2(500.0 + 900.0 * hash(n + 5.0) + sin(t * 1.4 + n * 2.0 + up * 9.0) * 16.0, 1700.0 - 1750.0 * up);
        float far = length(off);
        c += vec3(0.8, 1.0, 1.0) * (0.55 * smoothstep(3.0, 0.0, abs(far - size)) + 0.13 * smoothstep(size, size - 3.0, far));
        c += 0.8 * smoothstep(size * 0.3, size * 0.12, length(off + size * vec2(0.35, 0.38)));
    }
    return c;
}";

/// The sea is drawn a little transparent. Only there, things move.
const BEACH: &str = r"
vec3 behind(vec2 p) {
    vec4 d = texture(still, at);
    if (d.a > 0.95) return d.rgb;
    float near = clamp((p.y - 860.0) / 360.0, 0.0, 1.0);
    vec2 roll = vec2(sin(p.y * mix(0.35, 0.06, near) + t * 1.3), 0.4 * sin(p.x * 0.012 + t * 1.6)) * mix(0.8, 4.5, near);
    vec4 moved = texture(still, at + roll / part.zw);
    vec3 c = moved.a > 0.95 ? d.rgb : moved.rgb;
    // The sun glitters on the waves, most of all below it.
    vec2 q = vec2(p.x * mix(0.05, 0.018, near), p.y * mix(0.4, 0.09, near));
    float wave = sin(q.x + 1.8 * sin(q.y + t * 0.9)) * sin(q.y * 1.7 - t * 1.1 + 1.3 * sin(q.x * 0.7));
    float sun = exp(-pow((p.x - 1180.0) / mix(90.0, 260.0, near), 2.0));
    c += vec3(1.0, 0.98, 0.85) * smoothstep(0.62, 0.95, wave) * (0.22 + 0.75 * sun);
    return c - 0.05 * smoothstep(0.5, 1.0, -wave);
}";

const BIRDS: &str = r"
vec3 behind(vec2 p) {
    vec3 c = texture(still, at).rgb;
    for (int i = 0; i < 7; i++) {
        float n = float(i), size = 13.0 + 9.0 * hash(n + 2.0);
        float along = fract(hash(n) * 0.35 + t * 0.017);
        vec2 at_ = vec2(-150.0 + 2200.0 * along, 470.0 + 190.0 * hash(n + 7.0) + 34.0 * sin(t * 0.35 + n) - 90.0 * along);
        vec2 off = (p - at_) / size;
        float x = abs(off.x);
        float beat = sin(t * (6.0 + 2.0 * hash(n + 4.0)) + n * 1.9) * 0.55 - 0.18;
        float wing = off.y - beat * x * 0.9 + 0.3 * sin(x * 1.6);
        float d = max(abs(wing) - 0.13 * (1.25 - x * 0.6), x - 1.9);
        c = mix(c, vec3(0.2, 0.19, 0.3), 0.8 * smoothstep(0.09, -0.04, d));
    }
    return c;
}";

const SNOW: &str = r"
vec3 behind(vec2 p) {
    vec3 c = texture(still, at).rgb;
    for (int i = 0; i < 4; i++) {
        float n = float(i), cell = 150.0 - 26.0 * n;
        vec2 q = p + vec2(26.0 * sin(t * 0.5 + n * 2.0 + p.y * 0.004), -t * (120.0 - 20.0 * n));
        vec2 field = floor(q / cell), in_ = fract(q / cell) * cell;
        vec2 h = hash2(field + n * 17.0);
        float size = (11.0 - 2.0 * n) * (0.45 + 0.55 * h.x);
        vec2 flake = size + h * (cell - 2.0 * size) + vec2(6.0 * sin(t * 1.3 + h.y * 9.0), 0.0);
        c = mix(c, vec3(1.0), (0.92 - 0.14 * n) * smoothstep(size, size * 0.35, length(in_ - flake)));
    }
    return c;
}";

/// Where the drawing is a little transparent, there is nothing but stars.
const SPACE: &str = r"
vec3 behind(vec2 p) {
    vec4 d = texture(still, at);
    if (d.a > 0.95) return d.rgb;
    vec3 c = d.rgb;
    for (int i = 0; i < 3; i++) {
        float n = float(i), cell = 62.0 + 46.0 * n;
        vec2 q = p + vec2(t * (2.0 + 3.0 * n), t * 0.6 * n);
        vec2 field = floor(q / cell), in_ = fract(q / cell);
        vec2 h = hash2(field + n * 31.0), star = 0.2 + 0.6 * h;
        vec2 off = (in_ - star) * cell;
        float bright = pow(hash(h.x * 91.0 + h.y * 17.0), 3.0) * (0.65 + 0.35 * sin(t * (1.0 + 2.5 * h.x) + h.y * 40.0));
        float shine = exp(-dot(off, off) / (1.5 + 3.5 * n * bright)) + 0.35 * bright * exp(-abs(off.x * off.y) * 0.5) * exp(-length(off) * 0.16);
        c += mix(vec3(0.75, 0.86, 1.0), vec3(1.0, 0.86, 0.7), h.y) * bright * shine * 1.6;
    }
    // Now and then one falls.
    float when = floor(t / 5.0), go = fract(t / 5.0) * 6.0;
    vec2 from = vec2(600.0 + 900.0 * hash(when), 180.0 + 420.0 * hash(when + 5.0));
    vec2 off = p - from - vec2(-520.0, 250.0) * go;
    float tail = dot(off, normalize(vec2(520.0, -250.0))), side = dot(off, normalize(vec2(250.0, 520.0)));
    if (go < 1.0 && tail > 0.0) c += vec3(0.9, 0.95, 1.0) * exp(-side * side * 0.12) * smoothstep(210.0, 0.0, tail) * sin(go * 3.1416);
    return c;
}";

const PARTY: &str = r"
vec3 colour(float n) { return 0.55 + 0.45 * cos(6.2832 * (n + vec3(0.0, 0.33, 0.67))); }
vec3 behind(vec2 p) {
    vec3 c = texture(still, at).rgb;
    vec2 off = p - vec2(1010.0, 520.0);
    float far = length(off), way = atan(off.y, off.x);
    // Beams from the ball, and its spots that wander over the wall.
    float open = smoothstep(140.0, 330.0, far) * exp(-far * 0.0011);
    for (int i = 0; i < 5; i++) {
        float n = float(i);
        float aim = 1.57 + 1.35 * sin(t * (0.42 + 0.09 * n) + n * 1.9);
        c += colour(n * 0.2 + t * 0.03) * 0.5 * open * smoothstep(0.17, 0.0, abs(way - aim));
    }
    vec2 q = vec2(way * 4.5 + t * 0.35, log(far + 1.0) * 5.0);
    vec2 h = hash2(floor(q));
    c += colour(h.x) * 0.34 * smoothstep(0.26, 0.12, length(fract(q) - 0.5)) * smoothstep(150.0, 260.0, far) * step(0.35, h.y);
    for (int i = 0; i < 3; i++) {
        float n = float(i), cell = 170.0 - 30.0 * n;
        vec2 s = p + vec2(30.0 * sin(t * 0.7 + n), -t * (150.0 - 30.0 * n));
        vec2 k = hash2(floor(s / cell) + n * 13.0), in_ = (fract(s / cell) - 0.2 - 0.6 * k) * cell;
        float spin = t * (2.0 + 3.0 * k.x) + k.y * 6.28;
        in_ = mat2(cos(spin), sin(spin), -sin(spin), cos(spin)) * in_;
        in_.y /= 0.25 + 0.75 * abs(cos(spin * 1.7));
        vec2 edge = smoothstep(vec2(9.5, 6.0), vec2(7.5, 4.0), abs(in_));
        c = mix(c, colour(k.y * 3.0 + 0.1), edge.x * edge.y * 0.95);
    }
    return c;
}";

/// Keeps only what is not a person, in a smaller picture.
const LEAVE_OUT: &str = r"#version 300 es
precision highp float;
uniform sampler2D camera, mask;
in vec2 at;
out vec4 pixel;
void main() {
    // This is drawn upside down, because a picture from the camera has its top first.
    vec2 here = vec2(at.x, 1.0 - at.y);
    float open = 1.0 - smoothstep(0.1, 0.6, texture(mask, here).r);
    pixel = vec4(texture(camera, here).rgb * open, open);
}";

/// Spreads every point along one direction. Twice, sideways and up, makes it soft all around.
const SOFTEN: &str = r"#version 300 es
precision highp float;
uniform sampler2D camera;
uniform vec2 way;
in vec2 at;
out vec4 pixel;
void main() {
    vec2 here = vec2(at.x, 1.0 - at.y);
    vec4 sum = vec4(0.0);
    float all = 0.0;
    for (int i = -8; i <= 8; i++) {
        float n = float(i), share = exp(-n * n / 26.0);
        sum += texture(camera, here + way * n) * share;
        all += share;
    }
    pixel = sum / all;
}";

/// A small picture to draw on.
struct Paper {
    picture: WebGlTexture,
    frame: WebGlFramebuffer,
}

/// The blurred room needs some work before it can be drawn.
struct Soft {
    leave_out: WebGlProgram,
    soften: WebGlProgram,
    way: Option<WebGlUniformLocation>,
    papers: [Paper; 2],
    size: (i32, i32),
}

/// One backdrop, ready to be drawn.
pub(crate) struct Scenery {
    pub(crate) backdrop: Backdrop,
    program: WebGlProgram,
    part: Option<WebGlUniformLocation>,
    t: Option<WebGlUniformLocation>,
    mask: WebGlTexture,
    drawing: Option<HtmlImageElement>,
    still: WebGlTexture,
    /// The size of the picture that `still` was made for.
    size: (u32, u32),
    soft: Option<Soft>,
}

impl Scenery {
    pub(crate) fn new(
        gl: &Gl,
        backdrop: Backdrop,
        drawing: Option<HtmlImageElement>,
    ) -> Result<Self, JsValue> {
        let program = link(gl, WHOLE, &[START, backdrop.moves(), END].concat())?;
        gl.use_program(Some(&program));
        for (at, name) in (0..).zip(["camera", "mask", "still"]) {
            gl.uniform1i(gl.get_uniform_location(&program, name).as_ref(), at);
        }
        let soft = if backdrop == Backdrop::Blur {
            Some(Soft::new(gl)?)
        } else {
            None
        };
        Ok(Self {
            backdrop,
            part: gl.get_uniform_location(&program, "part"),
            t: gl.get_uniform_location(&program, "t"),
            program,
            mask: texture(gl)?,
            drawing,
            still: texture(gl)?,
            size: (0, 0),
            soft,
        })
    }

    /// Draws the kept picture `camera` with the backdrop behind everybody.
    pub(crate) fn draw(
        &mut self,
        gl: &Gl,
        camera: &WebGlTexture,
        (wide, high): (u32, u32),
        mask: &[u8],
        t: f32,
    ) -> Result<(), JsValue> {
        gl.active_texture(Gl::TEXTURE1);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.mask));
        gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            Gl::TEXTURE_2D,
            0,
            Gl::R8.cast_signed(),
            MASK,
            MASK,
            0,
            Gl::RED,
            Gl::UNSIGNED_BYTE,
            Some(mask),
        )?;
        gl.active_texture(Gl::TEXTURE0);
        gl.disable(Gl::DEPTH_TEST);
        let shape = part(short(wide) / short(high.max(1)));
        if let Some(soft) = &mut self.soft {
            soft.make(gl, camera, (wide, high))?;
        } else if self.size != (wide, high) {
            self.fit(gl, shape, (wide, high))?;
        }

        gl.use_program(Some(&self.program));
        gl.uniform4fv_with_f32_array(self.part.as_ref(), &shape);
        gl.uniform1f(self.t.as_ref(), t % 3_600.0);
        gl.active_texture(Gl::TEXTURE2);
        let still = self
            .soft
            .as_ref()
            .map_or(&self.still, |soft| &soft.papers[0].picture);
        gl.bind_texture(Gl::TEXTURE_2D, Some(still));
        gl.active_texture(Gl::TEXTURE0);
        gl.bind_texture(Gl::TEXTURE_2D, Some(camera));
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        gl.enable(Gl::DEPTH_TEST);
        Ok(())
    }

    /// Turns the right part of the drawing into points, once for every size of the picture.
    fn fit(&mut self, gl: &Gl, shape: [f32; 4], (wide, high): (u32, u32)) -> Result<(), JsValue> {
        let Some(drawing) = &self.drawing else {
            return Ok(());
        };
        let long = wide.max(high).max(1);
        let scale = f64::from(SHARP.min(long)) / f64::from(long);
        let paper: HtmlCanvasElement = web_sys::window()
            .and_then(|window| window.document())
            .ok_or("no page")?
            .create_element("canvas")?
            .unchecked_into();
        paper.set_width(whole(f64::from(wide) * scale));
        paper.set_height(whole(f64::from(high) * scale));
        let pen: CanvasRenderingContext2d =
            paper.get_context("2d")?.ok_or("no pen")?.unchecked_into();
        let [left, top, across, down] = shape.map(f64::from);
        pen.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
            drawing,
            left,
            top,
            across,
            down,
            0.0,
            0.0,
            paper.width().into(),
            paper.height().into(),
        )?;
        gl.active_texture(Gl::TEXTURE2);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.still));
        gl.tex_image_2d_with_u32_and_u32_and_html_canvas_element(
            Gl::TEXTURE_2D,
            0,
            Gl::RGBA.cast_signed(),
            Gl::RGBA,
            Gl::UNSIGNED_BYTE,
            &paper,
        )?;
        gl.active_texture(Gl::TEXTURE0);
        self.size = (wide, high);
        Ok(())
    }

    /// Gives its memory back.
    pub(crate) fn forget(&self, gl: &Gl) {
        gl.delete_program(Some(&self.program));
        gl.delete_texture(Some(&self.mask));
        gl.delete_texture(Some(&self.still));
        if let Some(soft) = &self.soft {
            gl.delete_program(Some(&soft.leave_out));
            gl.delete_program(Some(&soft.soften));
            for paper in &soft.papers {
                gl.delete_framebuffer(Some(&paper.frame));
                gl.delete_texture(Some(&paper.picture));
            }
        }
    }
}

impl Soft {
    fn new(gl: &Gl) -> Result<Self, JsValue> {
        let leave_out = link(gl, WHOLE, LEAVE_OUT)?;
        gl.use_program(Some(&leave_out));
        gl.uniform1i(gl.get_uniform_location(&leave_out, "mask").as_ref(), 1);
        let soften = link(gl, WHOLE, SOFTEN)?;
        let paper = || -> Result<Paper, JsValue> {
            Ok(Paper {
                picture: texture(gl)?,
                frame: gl.create_framebuffer().ok_or("no memory")?,
            })
        };
        Ok(Self {
            way: gl.get_uniform_location(&soften, "way"),
            leave_out,
            soften,
            papers: [paper()?, paper()?],
            size: (0, 0),
        })
    }

    /// Makes the soft picture. It ends up on the first paper.
    fn make(
        &mut self,
        gl: &Gl,
        camera: &WebGlTexture,
        (wide, high): (u32, u32),
    ) -> Result<(), JsValue> {
        // Nobody can see that a soft picture is small.
        let size = [wide, high].map(|side| (side / 4).max(1).cast_signed());
        let size = (size[0], size[1]);
        if self.size != size {
            for paper in &self.papers {
                gl.bind_texture(Gl::TEXTURE_2D, Some(&paper.picture));
                gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
                    Gl::TEXTURE_2D,
                    0,
                    Gl::RGBA8.cast_signed(),
                    size.0,
                    size.1,
                    0,
                    Gl::RGBA,
                    Gl::UNSIGNED_BYTE,
                    None,
                )?;
                gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&paper.frame));
                gl.framebuffer_texture_2d(
                    Gl::FRAMEBUFFER,
                    Gl::COLOR_ATTACHMENT0,
                    Gl::TEXTURE_2D,
                    Some(&paper.picture),
                    0,
                );
            }
            self.size = size;
        }
        gl.viewport(0, 0, size.0, size.1);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&self.papers[0].frame));
        gl.use_program(Some(&self.leave_out));
        gl.bind_texture(Gl::TEXTURE_2D, Some(camera));
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);

        gl.use_program(Some(&self.soften));
        // Two rounds, the second one wider, look smoother than one wide round. Every picture gets
        // equally soft, whatever its size.
        let [across, down] = [size.0, size.1].map(|side| short(side.cast_unsigned()));
        for step in [1.0, 2.2].map(|round| round * across.min(down) / 180.0) {
            for (from, to, way) in [(0, 1, [step / across, 0.0]), (1, 0, [0.0, step / down])] {
                gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&self.papers[to].frame));
                gl.bind_texture(Gl::TEXTURE_2D, Some(&self.papers[from].picture));
                gl.uniform2fv_with_f32_array(self.way.as_ref(), &way);
                gl.draw_arrays(Gl::TRIANGLES, 0, 3);
            }
        }
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        gl.viewport(0, 0, wide.cast_signed(), high.cast_signed());
        Ok(())
    }
}

/// An empty picture in the memory of the graphics card, that can be drawn at any size.
pub(crate) fn texture(gl: &Gl) -> Result<WebGlTexture, JsValue> {
    let texture = gl.create_texture().ok_or("no memory")?;
    gl.bind_texture(Gl::TEXTURE_2D, Some(&texture));
    for (name, value) in [
        (Gl::TEXTURE_MIN_FILTER, Gl::LINEAR),
        (Gl::TEXTURE_MAG_FILTER, Gl::LINEAR),
        (Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE),
        (Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameteri(Gl::TEXTURE_2D, name, value.cast_signed());
    }
    Ok(texture)
}

#[allow(clippy::cast_precision_loss, reason = "pictures are small")]
fn short(length: u32) -> f32 {
    length as f32
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pictures are small"
)]
fn whole(length: f64) -> u32 {
    length.round().max(1.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_of_a_drawing_shows_in_every_shape() {
        for (wide, high) in [
            (9.0, 16.0),
            (16.0, 9.0),
            (3.0, 4.0),
            (4.0, 3.0),
            (1.0, 1.0),
            (9.0, 21.0),
        ] {
            let aspect = wide / high;
            let [left, top, across, down] = part(aspect);
            assert!((across / down - aspect).abs() < 0.001, "{wide}:{high}");
            assert!(left >= 0.0 && left + across <= DRAWN[0] + 0.01);
            assert!(top >= 0.0 && top + down <= DRAWN[1] + 0.01);
            assert!(down >= NEEDED[1] - 0.01, "{wide}:{high} shows too little");
            assert!(top <= ABOVE + 0.01 && top + down >= ABOVE + NEEDED[1] - 0.01);
            // Very high pictures lose a little at the sides.
            assert!(across >= NEEDED[0].min(DRAWN[1] * aspect) - 0.01);
        }
    }

    #[test]
    fn numbers_and_backdrops_belong_together() {
        for (number, backdrop) in (0..).zip(Backdrop::ALL) {
            assert_eq!(backdrop as u8, number);
            assert_eq!(Backdrop::from_number(number), Some(backdrop));
        }
        assert_eq!(Backdrop::from_number(8), None);
        assert!(
            Backdrop::ALL
                .iter()
                .all(|one| one.drawing().is_some() == (*one != Backdrop::Blur))
        );
    }
}
