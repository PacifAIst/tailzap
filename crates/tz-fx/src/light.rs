// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Light, smoke and confetti: flat pieces that always face us. The graphics card draws all of them at
//! once, so a hundred cost hardly more than one.

use js_sys::Float32Array;
use wasm_bindgen::JsValue;
use web_sys::{
    WebGl2RenderingContext as Gl, WebGlBuffer, WebGlProgram, WebGlUniformLocation,
    WebGlVertexArrayObject,
};

use crate::math::{Pose, V3};
use crate::painter::link;

/// What a piece looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A soft ball of light, smoke or shadow.
    Glow = 0,
    /// A glint with four points.
    Glint = 1,
    Ring = 2,
    /// Beams of light from the middle.
    Beams = 3,
    /// Confetti.
    Paper = 4,
    /// A line with soft ends.
    Streak = 5,
}

/// One piece in one picture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spark {
    pub(crate) kind: Kind,
    pub(crate) place: V3,
    /// Half of its width and of its height.
    pub(crate) size: [f32; 2],
    /// In degrees.
    pub(crate) turn: f32,
    pub(crate) color: [f32; 3],
    /// From 0 to 1.
    pub(crate) power: f32,
    /// 0 only adds light to what is behind it, 1 covers it like paint.
    pub(crate) solid: f32,
    /// Whether all figures are in front of it.
    pub(crate) behind: bool,
}

/// How many numbers a piece has.
const NUMBERS: i32 = 12;

const CORNERS: &str = r"#version 300 es
uniform mat4 view;
layout(location = 0) in vec4 place;
layout(location = 1) in vec4 shape;
layout(location = 2) in vec4 color;
out vec2 at;
out vec4 tint;
flat out vec2 how;
void main() {
    at = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0;
    tint = color;
    how = shape.zw;
    float s = sin(place.w), c = cos(place.w);
    vec2 corner = mat2(c, s, -s, c) * (at * shape.xy);
    gl_Position = view * vec4(place.xy + corner, place.z, 1.0);
}";

const COLORS: &str = r"#version 300 es
precision highp float;
in vec2 at;
in vec4 tint;
flat in vec2 how;
out vec4 pixel;
void main() {
    int kind = int(how.x + 0.5);
    float far = length(at), strong = 1.0;
    if (kind == 0) {
        strong = (exp(-4.0 * far * far) - 0.0183) * 1.0187;
    } else if (kind == 1) {
        vec2 a = sqrt(abs(at));
        strong = smoothstep(0.0, 0.3, 1.0 - a.x - a.y) + 0.45 * max(0.0, exp(-14.0 * far * far) - 0.01);
    } else if (kind == 2) {
        strong = pow(max(0.0, 1.0 - abs(far - 0.82) / 0.18), 1.5);
    } else if (kind == 3) {
        float angle = atan(at.y, at.x);
        float beam = 0.8 * smoothstep(0.2, 0.8, 0.5 + 0.5 * cos(angle * 12.0))
            + 0.4 * smoothstep(0.4, 0.95, 0.5 + 0.5 * cos(angle * 7.0 + 1.3));
        strong = beam * smoothstep(0.02, 0.3, far) * pow(max(0.0, 1.0 - far), 1.2);
    } else if (kind == 5) {
        strong = pow(max(0.0, 1.0 - abs(at.y)), 1.4) * (1.0 - at.x * at.x);
    }
    strong = clamp(strong, 0.0, 1.0) * tint.a;
    pixel = vec4(tint.rgb * strong, strong * how.y);
}";

/// Draws the pieces.
pub(crate) struct Lights {
    program: WebGlProgram,
    view: Option<WebGlUniformLocation>,
    pieces: WebGlBuffer,
    corners: WebGlVertexArrayObject,
}

impl Lights {
    pub(crate) fn new(gl: &Gl) -> Result<Self, JsValue> {
        let program = link(gl, CORNERS, COLORS)?;
        let view = gl.get_uniform_location(&program, "view");
        let corners = gl.create_vertex_array().ok_or("no memory")?;
        let pieces = gl.create_buffer().ok_or("no memory")?;
        gl.bind_vertex_array(Some(&corners));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&pieces));
        for at in 0..3 {
            gl.enable_vertex_attrib_array(at);
            let offset = i32::try_from(at * 16).unwrap_or_default();
            gl.vertex_attrib_pointer_with_i32(at, 4, Gl::FLOAT, false, NUMBERS * 4, offset);
            gl.vertex_attrib_divisor(at, 1);
        }
        gl.bind_vertex_array(None);
        Ok(Self {
            program,
            view,
            pieces,
            corners,
        })
    }

    /// Draws some pieces, one over the other. Figures that were painted before hide them, unless they
    /// are `behind` everything anyway.
    pub(crate) fn paint(&self, gl: &Gl, view: &Pose, sparks: &[Spark], behind: bool) {
        let mut count = 0;
        let mut numbers = Vec::new();
        for spark in sparks {
            if spark.behind != behind || spark.power <= 0.0 {
                continue;
            }
            let V3 { x, y, z } = spark.place;
            let [wide, high] = spark.size;
            let [r, g, b] = spark.color;
            numbers.extend([x, y, z, spark.turn.to_radians()]);
            numbers.extend([wide, high, f32::from(spark.kind as u8), spark.solid]);
            numbers.extend([r, g, b, spark.power]);
            count += 1;
        }
        if count == 0 {
            return;
        }
        gl.use_program(Some(&self.program));
        gl.uniform_matrix4fv_with_f32_array(self.view.as_ref(), false, &view.0);
        gl.bind_vertex_array(Some(&self.corners));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.pieces));
        gl.buffer_data_with_array_buffer_view(
            Gl::ARRAY_BUFFER,
            &Float32Array::from(numbers.as_slice()),
            Gl::STREAM_DRAW,
        );
        gl.enable(Gl::BLEND);
        gl.depth_mask(false);
        if behind {
            gl.disable(Gl::DEPTH_TEST);
        }
        gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, count);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_mask(true);
        gl.disable(Gl::BLEND);
        gl.bind_vertex_array(None);
    }
}
