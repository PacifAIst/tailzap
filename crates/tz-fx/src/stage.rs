//! Draws the splashes on a transparent canvas that lies over the picture.

use js_sys::{Float32Array, Uint16Array};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlContextAttributes, WebGlProgram,
    WebGlShader, WebGlUniformLocation, WebGlVertexArrayObject,
};

use crate::figure::{Figure, build};
use crate::math::Pose;
use crate::scene::{SECONDS, Splash, TALL, scene};

/// How far away the camera is.
const DISTANCE: f32 = 14.0;
/// More splashes at once would only be a mess.
const MOST: usize = 4;

const CORNERS: &str = r"#version 300 es
uniform mat4 view, pose;
layout(location = 0) in vec3 place;
layout(location = 1) in vec3 up;
out vec3 facing, spot;
void main() {
    vec4 at = pose * vec4(place, 1.0);
    // Right for figures that are squeezed or mirrored too.
    vec3 a = pose[0].xyz, b = pose[1].xyz, c = pose[2].xyz;
    facing = mat3(cross(b, c), cross(c, a), cross(a, b)) * up * sign(dot(a, cross(b, c)));
    spot = at.xyz;
    gl_Position = view * at;
}";

const COLORS: &str = r"#version 300 es
precision highp float;
uniform vec3 color;
uniform float glow, far;
in vec3 facing, spot;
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
    pixel = vec4(pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);
}";

/// One colour of a figure, in the memory of the graphics card.
struct Drawn {
    color: [f32; 3],
    corners: WebGlVertexArrayObject,
    count: i32,
}

/// A canvas on which splashes play.
pub struct Stage {
    canvas: HtmlCanvasElement,
    gl: Gl,
    program: WebGlProgram,
    view: Option<WebGlUniformLocation>,
    pose: Option<WebGlUniformLocation>,
    color: Option<WebGlUniformLocation>,
    glow: Option<WebGlUniformLocation>,
    figures: Vec<(Figure, Vec<Drawn>)>,
    playing: Vec<(Splash, f64)>,
    /// For people who asked their device for less movement: every figure stands still.
    calm: bool,
}

impl Stage {
    /// Prepares a canvas. With `calm`, figures appear without moving.
    ///
    /// # Errors
    ///
    /// Fails if the browser has no WebGL 2.
    pub fn new(canvas: HtmlCanvasElement, calm: bool) -> Result<Self, JsValue> {
        let options = WebGlContextAttributes::new();
        options.set_antialias(true);
        options.set_premultiplied_alpha(true);
        let gl: Gl = canvas
            .get_context_with_context_options("webgl2", &options)?
            .ok_or("this browser has no WebGL 2")?
            .unchecked_into();
        let program = gl.create_program().ok_or("no program")?;
        for (kind, text) in [(Gl::VERTEX_SHADER, CORNERS), (Gl::FRAGMENT_SHADER, COLORS)] {
            gl.attach_shader(&program, &compile(&gl, kind, text)?);
        }
        gl.link_program(&program);
        if gl
            .get_program_parameter(&program, Gl::LINK_STATUS)
            .is_falsy()
        {
            return Err(gl.get_program_info_log(&program).unwrap_or_default().into());
        }
        gl.use_program(Some(&program));
        gl.enable(Gl::DEPTH_TEST);
        gl.uniform1f(gl.get_uniform_location(&program, "far").as_ref(), DISTANCE);
        let place = |name| gl.get_uniform_location(&program, name);
        let (view, pose) = (place("view"), place("pose"));
        let (color, glow) = (place("color"), place("glow"));
        Ok(Self {
            canvas,
            gl,
            program,
            view,
            pose,
            color,
            glow,
            figures: Vec::new(),
            playing: Vec::new(),
            calm,
        })
    }

    /// Makes one figure that is still missing. Returns whether there are more. Call it in quiet
    /// moments, so that the first splash doesn't have to wait.
    ///
    /// # Errors
    ///
    /// Fails if the graphics card has no memory left.
    pub fn prepare(&mut self) -> Result<bool, JsValue> {
        let missing = |figure: &&Figure| self.figures.iter().all(|(known, _)| known != *figure);
        if let Some(figure) = Figure::ALL.iter().find(missing) {
            self.make(*figure)?;
        }
        Ok(self.figures.len() < Figure::ALL.len())
    }

    fn make(&mut self, figure: Figure) -> Result<(), JsValue> {
        let mut drawn = Vec::new();
        for part in build(figure) {
            let gl = &self.gl;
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
            let count = i32::try_from(part.mesh.triangles.len()).map_err(|_| "too large")?;
            drawn.push(Drawn {
                color: part.color,
                corners,
                count,
            });
        }
        self.figures.push((figure, drawn));
        Ok(())
    }

    /// Starts a splash. `now` is in milliseconds.
    pub fn play(&mut self, splash: Splash, now: f64) {
        if self.playing.len() == MOST {
            self.playing.remove(0);
        }
        self.playing.push((splash, now));
    }

    /// Draws the picture for this moment. Returns whether anything is still moving.
    ///
    /// # Errors
    ///
    /// Fails if the graphics card has no memory left.
    pub fn draw(&mut self, now: f64) -> Result<bool, JsValue> {
        self.fit();
        self.clear();
        let playing = self.playing.clone();
        for (splash, start) in playing {
            let t = if self.calm {
                moment(splash).0
            } else {
                seconds(now - start)
            };
            self.actors(splash, t, 1.0)?;
        }
        self.playing
            .retain(|(_, start)| seconds(now - start) < SECONDS);
        Ok(!self.playing.is_empty())
    }

    /// Draws one moment of a splash that says what it is, for its button.
    ///
    /// # Errors
    ///
    /// Fails if the graphics card has no memory left.
    pub fn still(&mut self, splash: Splash, size: u32) -> Result<&HtmlCanvasElement, JsValue> {
        self.canvas.set_width(size);
        self.canvas.set_height(size);
        self.clear();
        let (t, closer) = moment(splash);
        self.actors(splash, t, closer)?;
        Ok(&self.canvas)
    }

    /// `closer` is 1 for the whole scene and more for a part of it, as with a zoom lens.
    fn actors(&mut self, splash: Splash, t: f32, closer: f32) -> Result<(), JsValue> {
        let gl = &self.gl;
        let aspect =
            pixels(gl.drawing_buffer_width()) / pixels(gl.drawing_buffer_height()).max(1.0);
        let view = Pose::camera(TALL / closer, DISTANCE, aspect);
        gl.use_program(Some(&self.program));
        gl.uniform_matrix4fv_with_f32_array(self.view.as_ref(), false, &view.0);
        for actor in scene(splash, t, TALL * aspect) {
            if !self
                .figures
                .iter()
                .any(|(figure, _)| *figure == actor.figure)
            {
                self.make(actor.figure)?;
            }
            let gl = &self.gl;
            gl.uniform_matrix4fv_with_f32_array(self.pose.as_ref(), false, &actor.pose.0);
            gl.uniform1f(self.glow.as_ref(), actor.glow);
            let parts = self
                .figures
                .iter()
                .find(|(figure, _)| *figure == actor.figure);
            for part in parts.into_iter().flat_map(|(_, parts)| parts) {
                gl.uniform3fv_with_f32_array(self.color.as_ref(), &part.color);
                gl.bind_vertex_array(Some(&part.corners));
                gl.draw_elements_with_i32(Gl::TRIANGLES, part.count, Gl::UNSIGNED_SHORT, 0);
            }
        }
        Ok(())
    }

    /// As many pixels as the screen can show, but not more than two per unit of length.
    fn fit(&self) {
        let sharp = web_sys::window()
            .map_or(1.0, |window| window.device_pixel_ratio())
            .min(2.0);
        let [wide, high] = [self.canvas.client_width(), self.canvas.client_height()]
            .map(|length| round(f64::from(length) * sharp));
        if (self.canvas.width(), self.canvas.height()) != (wide, high) {
            self.canvas.set_width(wide);
            self.canvas.set_height(high);
        }
    }

    fn clear(&self) {
        let gl = &self.gl;
        gl.viewport(0, 0, gl.drawing_buffer_width(), gl.drawing_buffer_height());
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
    }
}

/// The moment of a splash that says best what it is, and how close to look at it.
fn moment(splash: Splash) -> (f32, f32) {
    match splash {
        Splash::Hearts => (0.3, 2.3),
        Splash::Clap => (0.43, 1.4),
        Splash::Fine => (0.8, 1.45),
        Splash::Star => (0.95, 1.9),
        Splash::Angry => (0.6, 2.3),
        Splash::Zap => (0.72, 1.35),
        Splash::Smile => (1.35, 1.75),
        Splash::Bye => (0.62, 1.3),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "splashes last for seconds, not for ages"
)]
fn seconds(ms: f64) -> f32 {
    (ms / 1_000.0) as f32
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "screens are small"
)]
fn round(length: f64) -> u32 {
    length.round().max(1.0) as u32
}

#[allow(clippy::cast_precision_loss, reason = "screens are small")]
fn pixels(count: i32) -> f32 {
    count as f32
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
