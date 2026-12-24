//! The camera picture with things to wear on it.

use tz_wire::face::{Head, ZOOM};
use wasm_bindgen::JsValue;
use web_sys::{
    HtmlCanvasElement, HtmlVideoElement, WebGl2RenderingContext as Gl, WebGlProgram, WebGlTexture,
};

use crate::math::Pose;
use crate::painter::{Painter, link};
use crate::wear::{Item, dress};

/// One triangle that is larger than the canvas.
const WHOLE: &str = r"#version 300 es
out vec2 at;
void main() {
    vec2 corner = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    at = vec2(corner.x + 1.0, 1.0 - corner.y) * 0.5;
    gl_Position = vec4(corner, 0.0, 1.0);
}";

const COPY: &str = r"#version 300 es
precision highp float;
uniform sampler2D camera;
in vec2 at;
out vec4 pixel;
void main() {
    pixel = vec4(texture(camera, at).rgb, 1.0);
}";

/// A picture of the camera that waits until it is known where the head is.
struct Kept {
    picture: WebGlTexture,
    wide: u32,
    high: u32,
}

/// Draws the camera picture together with what the person wears.
pub struct Portrait {
    canvas: HtmlCanvasElement,
    painter: Painter,
    copy: WebGlProgram,
    kept: Vec<Kept>,
}

impl Portrait {
    /// How many pictures can wait at the same time.
    pub const WAITING: usize = 3;

    /// Prepares a canvas.
    ///
    /// # Errors
    ///
    /// Fails if the browser has no WebGL 2.
    pub fn new(canvas: HtmlCanvasElement) -> Result<Self, JsValue> {
        let painter = Painter::new(&canvas, false)?;
        let gl = &painter.gl;
        let copy = link(gl, WHOLE, COPY)?;
        let mut kept = Vec::new();
        for _ in 0..Self::WAITING {
            let picture = gl.create_texture().ok_or("no memory")?;
            gl.bind_texture(Gl::TEXTURE_2D, Some(&picture));
            for (name, value) in [
                (Gl::TEXTURE_MIN_FILTER, Gl::LINEAR),
                (Gl::TEXTURE_MAG_FILTER, Gl::LINEAR),
                (Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE),
                (Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameteri(Gl::TEXTURE_2D, name, value.cast_signed());
            }
            kept.push(Kept {
                picture,
                wide: 0,
                high: 0,
            });
        }
        Ok(Self {
            canvas,
            painter,
            copy,
            kept,
        })
    }

    /// Keeps what the camera shows now, in place of an older picture.
    ///
    /// # Errors
    ///
    /// Fails if the graphics card has no memory left.
    pub fn keep(&mut self, number: usize, camera: &HtmlVideoElement) -> Result<(), JsValue> {
        let gl = &self.painter.gl;
        let kept = &mut self.kept[number % Self::WAITING];
        gl.bind_texture(Gl::TEXTURE_2D, Some(&kept.picture));
        gl.tex_image_2d_with_u32_and_u32_and_html_video_element(
            Gl::TEXTURE_2D,
            0,
            Gl::RGBA.cast_signed(),
            Gl::RGBA,
            Gl::UNSIGNED_BYTE,
            camera,
        )?;
        (kept.wide, kept.high) = (camera.video_width(), camera.video_height());
        Ok(())
    }

    /// Draws a kept picture. `t` is the time in seconds.
    ///
    /// # Errors
    ///
    /// Fails if the graphics card has no memory left.
    pub fn draw(
        &mut self,
        number: usize,
        head: Option<&Head>,
        items: &[Item],
        t: f32,
    ) -> Result<(), JsValue> {
        let kept = &self.kept[number % Self::WAITING];
        let (wide, high) = (kept.wide, kept.high);
        if (self.canvas.width(), self.canvas.height()) != (wide, high) {
            self.canvas.set_width(wide);
            self.canvas.set_height(high);
        }
        self.painter.clear();
        let gl = &self.painter.gl;
        gl.use_program(Some(&self.copy));
        gl.bind_texture(Gl::TEXTURE_2D, Some(&kept.picture));
        gl.disable(Gl::DEPTH_TEST);
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        gl.enable(Gl::DEPTH_TEST);
        if let Some(head) = head {
            let aspect = self.painter.aspect();
            // Half of the picture, at a distance of 1.
            let half = 0.5 / ZOOM;
            let half = if aspect > 1.0 {
                [half, half / aspect]
            } else {
                [half * aspect, half]
            };
            self.painter
                .paint(&Pose::lens(half), 0.0, &dress(items, head, t))?;
        }
        Ok(())
    }
}
