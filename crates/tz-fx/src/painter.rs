// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Draws figures with the graphics card.

use js_sys::{Float32Array, Uint16Array};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlContextAttributes, WebGlProgram,
    WebGlShader, WebGlUniformLocation, WebGlVertexArrayObject,
};

use crate::figure::{Figure, Finish, build};
use crate::light::Lights;
use crate::math::Pose;
use crate::scene::{Actor, Scene};

const CORNERS: &str = r"#version 300 es
uniform mat4 view, pose;
layout(location = 0) in vec3 place;
layout(location = 1) in vec3 up;
out vec3 facing, spot, inside, cheek;
void main() {
    vec4 at = pose * vec4(place, 1.0);
    // Right for figures that are squeezed or mirrored too.
    vec3 a = pose[0].xyz, b = pose[1].xyz, c = pose[2].xyz;
    facing = mat3(cross(b, c), cross(c, a), cross(a, b)) * up * sign(dot(a, cross(b, c)));
    spot = at.xyz;
    inside = place;
    cheek = mat3(pose) * vec3(sign(place.x) * 0.47, 0.0, 0.88);
    gl_Position = view * at;
}";

const COLORS: &str = r"#version 300 es
precision highp float;
uniform vec3 color;
uniform float glow, far;
uniform int finish;
in vec3 facing, spot, inside, cheek;
out vec4 pixel;
void main() {
    vec3 n = normalize(facing), eye = normalize(vec3(0.0, 0.0, far) - spot);
    // Soft plastic: a warm lamp at the upper left, a cool one at the right, and light from all around.
    vec3 lamp = normalize(vec3(-0.5, 0.8, 0.7));
    float warm = dot(n, lamp) * 0.5 + 0.5;
    float cool = max(dot(n, normalize(vec3(0.9, -0.2, 0.35))), 0.0);
    vec3 light = vec3(1.12, 1.07, 1.0) * warm * warm + vec3(0.16, 0.18, 0.3) * cool + vec3(0.32, 0.27, 0.24);
    float shine = max(dot(n, normalize(lamp + eye)), 0.0);
    float edge = pow(1.0 - max(dot(n, eye), 0.0), 3.0);
    vec3 c = color * light + pow(shine, 80.0) * 0.6 + pow(shine, 10.0) * 0.08;
    c += edge * 0.3 * mix(color, vec3(1.0), 0.5) + glow * (color + 0.12);
    float solid = 1.0;
    vec3 mirror = reflect(-eye, n);
    if (finish == 1) {
        // Gold mirrors a bright ceiling, a dark wall and a window.
        float sky = smoothstep(-0.35, 0.95, mirror.y);
        float window = smoothstep(0.62, 0.78, dot(mirror, normalize(vec3(-0.55, 0.62, 0.62))));
        float floor_light = smoothstep(0.35, 1.0, -mirror.y);
        c = color * (0.14 + 1.5 * sky * sky + 0.45 * floor_light) + window * mix(color, vec3(1.0), 0.6);
    } else if (finish == 2) {
        c = mix(color, vec3(1.0, 1.0, 0.92), pow(max(dot(n, eye), 0.0), 1.5) * 0.85) + 0.05;
    } else if (finish == 3) {
        // Dark glass with two streaks of light across each lens.
        float across = abs(inside.x) - 3.3 + (inside.y - 2.35) * 0.55 * sign(inside.x);
        float streak = smoothstep(0.62, 0.5, abs(across + 0.75)) + 0.6 * smoothstep(0.2, 0.12, abs(across - 0.35));
        solid = mix(0.94, 0.74, smoothstep(4.6, 0.4, inside.y));
        c = color * (0.6 + 0.8 * warm) + streak * 0.16 + edge * 0.25;
    } else if (finish == 4) {
        // Strongest in the middle, and gone when the cheek turns away.
        vec2 off = (vec2(abs(inside.x), inside.y) - vec2(4.5, -1.5)) / vec2(2.3, 2.0);
        solid = 0.5 * smoothstep(1.0, 0.0, length(off)) * smoothstep(0.36, 0.68, dot(normalize(cheek), eye));
        c = color;
    } else if (finish == 5) {
        solid = 0.75 * smoothstep(0.36, 0.68, dot(normalize(cheek), eye));
        c = color;
    } else if (finish == 6) {
        solid = 0.42 * pow(max(dot(n, eye), 0.0), 3.0);
        c = color;
    }
    pixel = vec4(pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2)) * solid, solid);
}";

/// One colour of a figure, in the memory of the graphics card.
struct Drawn {
    color: [f32; 3],
    finish: Finish,
    corners: WebGlVertexArrayObject,
    count: i32,
}

pub(crate) struct Painter {
    pub(crate) gl: Gl,
    program: WebGlProgram,
    view: Option<WebGlUniformLocation>,
    far: Option<WebGlUniformLocation>,
    pose: Option<WebGlUniformLocation>,
    color: Option<WebGlUniformLocation>,
    glow: Option<WebGlUniformLocation>,
    finish: Option<WebGlUniformLocation>,
    figures: Vec<(Figure, Vec<Drawn>)>,
    /// Only splashes need light.
    lights: Option<Lights>,
}

impl Painter {
    /// Prepares a canvas. `clear` ones let everything below them shine through.
    pub(crate) fn new(canvas: &HtmlCanvasElement, clear: bool) -> Result<Self, JsValue> {
        let options = WebGlContextAttributes::new();
        options.set_antialias(true);
        options.set_alpha(clear);
        options.set_premultiplied_alpha(true);
        // Safari may film a canvas only after it has been cleared for the next picture.
        options.set_preserve_drawing_buffer(!clear);
        let gl: Gl = canvas
            .get_context_with_context_options("webgl2", &options)?
            .ok_or("this browser has no WebGL 2")?
            .unchecked_into();
        let program = link(&gl, CORNERS, COLORS)?;
        gl.enable(Gl::DEPTH_TEST);
        gl.blend_func(Gl::ONE, Gl::ONE_MINUS_SRC_ALPHA);
        let place = |name| gl.get_uniform_location(&program, name);
        let (view, far, pose) = (place("view"), place("far"), place("pose"));
        let (color, glow, finish) = (place("color"), place("glow"), place("finish"));
        Ok(Self {
            gl,
            program,
            view,
            far,
            pose,
            color,
            glow,
            finish,
            figures: Vec::new(),
            lights: None,
        })
    }

    /// How wide the canvas is, compared with its height.
    pub(crate) fn aspect(&self) -> f32 {
        let [wide, high] = [
            self.gl.drawing_buffer_width(),
            self.gl.drawing_buffer_height(),
        ];
        pixels(wide) / pixels(high).max(1.0)
    }

    pub(crate) fn knows(&self, figure: Figure) -> bool {
        self.figures.iter().any(|(known, _)| *known == figure)
    }

    /// Makes a figure and gives it to the graphics card. Takes a few milliseconds.
    pub(crate) fn learn(&mut self, figure: Figure) -> Result<(), JsValue> {
        let gl = &self.gl;
        let mut drawn = Vec::new();
        for part in build(figure) {
            let corners = gl.create_vertex_array().ok_or("no memory")?;
            gl.bind_vertex_array(Some(&corners));
            gl.bind_buffer(Gl::ARRAY_BUFFER, gl.create_buffer().as_ref());
            gl.buffer_data_with_array_buffer_view(
                Gl::ARRAY_BUFFER,
                &Float32Array::from(part.mesh.corners.as_slice()),
                Gl::STATIC_DRAW,
            );
            for (at, offset) in [(0, 0), (1, 12)] {
                gl.enable_vertex_attrib_array(at);
                gl.vertex_attrib_pointer_with_i32(at, 3, Gl::FLOAT, false, 24, offset);
            }
            gl.bind_buffer(Gl::ELEMENT_ARRAY_BUFFER, gl.create_buffer().as_ref());
            gl.buffer_data_with_array_buffer_view(
                Gl::ELEMENT_ARRAY_BUFFER,
                &Uint16Array::from(part.mesh.triangles.as_slice()),
                Gl::STATIC_DRAW,
            );
            drawn.push(Drawn {
                color: part.color,
                finish: part.finish,
                corners,
                count: i32::try_from(part.mesh.triangles.len()).map_err(|_| "too large")?,
            });
        }
        gl.bind_vertex_array(None);
        self.figures.push((figure, drawn));
        Ok(())
    }

    /// Paints figures. `view` is the camera, and `far` its place in front of 0.
    pub(crate) fn paint(&mut self, view: &Pose, far: f32, actors: &[Actor]) -> Result<(), JsValue> {
        for actor in actors {
            if !self.knows(actor.figure) {
                self.learn(actor.figure)?;
            }
        }
        let gl = &self.gl;
        gl.use_program(Some(&self.program));
        gl.uniform_matrix4fv_with_f32_array(self.view.as_ref(), false, &view.0);
        gl.uniform1f(self.far.as_ref(), far);
        // First what only hides other things, then everything solid, then glass.
        for turn in 0..3 {
            gl.color_mask(turn > 0, turn > 0, turn > 0, turn > 0);
            gl.depth_mask(turn < 2);
            for actor in actors {
                let hides = matches!(actor.figure, Figure::Skull | Figure::Throat);
                if hides != (turn == 0) {
                    continue;
                }
                let parts = self
                    .figures
                    .iter()
                    .find(|(figure, _)| *figure == actor.figure);
                let parts = parts.into_iter().flat_map(|(_, parts)| parts);
                let clear = |part: &&Drawn| part.finish as i32 >= Finish::Glass as i32;
                for part in parts.filter(|part| hides || clear(part) == (turn == 2)) {
                    gl.uniform_matrix4fv_with_f32_array(self.pose.as_ref(), false, &actor.pose.0);
                    gl.uniform1f(self.glow.as_ref(), actor.glow);
                    gl.uniform3fv_with_f32_array(self.color.as_ref(), &part.color);
                    gl.uniform1i(self.finish.as_ref(), part.finish as i32);
                    gl.bind_vertex_array(Some(&part.corners));
                    if turn == 2 {
                        gl.enable(Gl::BLEND);
                    }
                    gl.draw_elements_with_i32(Gl::TRIANGLES, part.count, Gl::UNSIGNED_SHORT, 0);
                }
            }
        }
        gl.disable(Gl::BLEND);
        gl.depth_mask(true);
        gl.bind_vertex_array(None);
        Ok(())
    }

    /// Paints figures with their light: first what is behind them, then what is in front.
    pub(crate) fn paint_scene(
        &mut self,
        view: &Pose,
        far: f32,
        scene: &Scene,
    ) -> Result<(), JsValue> {
        if self.lights.is_none() {
            self.lights = Some(Lights::new(&self.gl)?);
        }
        if let Some(lights) = &self.lights {
            lights.paint(&self.gl, view, &scene.sparks, true);
        }
        self.paint(view, far, &scene.actors)?;
        if let Some(lights) = &self.lights {
            lights.paint(&self.gl, view, &scene.sparks, false);
        }
        Ok(())
    }

    /// Empties the canvas.
    pub(crate) fn clear(&self) {
        let gl = &self.gl;
        gl.viewport(0, 0, gl.drawing_buffer_width(), gl.drawing_buffer_height());
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
    }
}

#[allow(clippy::cast_precision_loss, reason = "screens are small")]
fn pixels(count: i32) -> f32 {
    count as f32
}

pub(crate) fn link(gl: &Gl, corners: &str, colors: &str) -> Result<WebGlProgram, JsValue> {
    let program = gl.create_program().ok_or("no program")?;
    for (kind, text) in [(Gl::VERTEX_SHADER, corners), (Gl::FRAGMENT_SHADER, colors)] {
        gl.attach_shader(&program, &compile(gl, kind, text)?);
    }
    gl.link_program(&program);
    if gl
        .get_program_parameter(&program, Gl::LINK_STATUS)
        .is_falsy()
    {
        return Err(gl.get_program_info_log(&program).unwrap_or_default().into());
    }
    Ok(program)
}

fn compile(gl: &Gl, kind: u32, text: &str) -> Result<WebGlShader, JsValue> {
    let shader = gl.create_shader(kind).ok_or("no shader")?;
    gl.shader_source(&shader, text);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .is_falsy()
    {
        return Err(gl.get_shader_info_log(&shader).unwrap_or_default().into());
    }
    Ok(shader)
}
