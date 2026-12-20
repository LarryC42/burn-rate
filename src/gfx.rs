//! GPU side of the scene: one full-screen triangle whose fragment shader
//! ray-marches the glass tower (see `scene.frag`).

use eframe::glow::{self, HasContext as _};

const VERT_SRC: &str = r#"
out vec2 vUv;
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    vUv = p;
    gl_Position = vec4(p, 0.0, 1.0);
}
"#;

const FRAG_SRC: &str = include_str!("scene.frag");

/// Everything the shader needs for one frame.
#[derive(Clone, Copy, Debug)]
pub struct Uniforms {
    pub res: [f32; 2],
    pub time: f32,
    pub ro: [f32; 3],
    pub ta: [f32; 3],
    pub focal: f32,
    pub cur: f32,
    pub tgt: f32,
    pub fill: f32,
    pub clock: f32,
    pub accent: [f32; 3],
    pub hms: [f32; 3],
    pub sec_frac: f32,
    pub focus: f32,
    /// Settings panel: centre x, y and half size (in screen heights, y up), then visibility.
    pub panel: [f32; 5],
}

pub struct SceneRenderer {
    program: glow::Program,
    vao: glow::VertexArray,
}

impl SceneRenderer {
    /// `defines` is a block of `#define`s shared with the UI overlay.
    pub fn new(gl: &glow::Context, defines: &str) -> Result<Self, String> {
        let header = if gl.version().is_embedded {
            "#version 300 es\nprecision highp float;\nprecision highp int;\n"
        } else {
            "#version 330 core\n"
        };
        unsafe {
            let program = gl.create_program()?;
            let sources = [
                (glow::VERTEX_SHADER, format!("{header}{VERT_SRC}")),
                (glow::FRAGMENT_SHADER, format!("{header}{defines}{FRAG_SRC}")),
            ];
            let mut shaders = Vec::new();
            for (kind, src) in &sources {
                let shader = gl.create_shader(*kind)?;
                gl.shader_source(shader, src);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(format!("shader compile error:\n{}", gl.get_shader_info_log(shader)));
                }
                gl.attach_shader(program, shader);
                shaders.push(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(format!("shader link error:\n{}", gl.get_program_info_log(program)));
            }
            for shader in shaders {
                gl.detach_shader(program, shader);
                gl.delete_shader(shader);
            }
            let vao = gl.create_vertex_array()?;
            Ok(Self { program, vao })
        }
    }

    pub fn paint(&self, gl: &glow::Context, u: &Uniforms) {
        unsafe {
            gl.use_program(Some(self.program));
            let loc = |name: &str| gl.get_uniform_location(self.program, name);
            let f1 = |name: &str, v: f32| gl.uniform_1_f32(loc(name).as_ref(), v);
            let f3 = |name: &str, v: [f32; 3]| gl.uniform_3_f32(loc(name).as_ref(), v[0], v[1], v[2]);
            gl.uniform_2_f32(loc("uRes").as_ref(), u.res[0], u.res[1]);
            f1("uTime", u.time);
            f3("uRo", u.ro);
            f3("uTa", u.ta);
            f1("uFocal", u.focal);
            f1("uCur", u.cur);
            f1("uTgt", u.tgt);
            f1("uFill", u.fill);
            f1("uClock", u.clock);
            f3("uAccent", u.accent);
            f3("uHMS", u.hms);
            f1("uSecFrac", u.sec_frac);
            f1("uFocus", u.focus);
            gl.uniform_4_f32(loc("uPanel").as_ref(), u.panel[0], u.panel[1], u.panel[2], u.panel[3]);
            f1("uPanelVis", u.panel[4]);
            gl.disable(glow::BLEND);
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.enable(glow::BLEND);
        }
    }
}
