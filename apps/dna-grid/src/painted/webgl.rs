//! Paints a drawing list with WebGL2, exactly as Windows mixes text with its paper.
//!
//! Boxes are drawn as they are. Each character's steps (0 to 6) for red, green and blue are added into a second picture,
//! and its colour is put in a third. A last pass mixes the three by Windows' rule in whole numbers, so nothing depends on
//! how a graphics chip rounds when it blends: no value of 257,100 compared was off (dc-bh2hz).

use super::characters::Characters;
use super::list::{Bounds, List};
use super::list::{Drawing, Font};
use super::pictures::Pictures;
use calc_glyphs::Blend;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::{
    self, CanvasRenderingContext2d, HtmlCanvasElement, ImageBitmap, ImageBitmapRenderingContext, OffscreenCanvas,
    WebGl2RenderingContext as Gl, WebGlFramebuffer, WebGlProgram, WebGlTexture, WebGlUniformLocation, WebGlVertexArrayObject,
};
use std::collections::BTreeMap;

const HEAD: &str = "#version 300 es\nprecision highp float;precision highp int;";
const EVERYWHERE: &str = "void main(){vec2 p=vec2((gl_VertexID&1)*4-1,(gl_VertexID&2)*2-1);gl_Position=vec4(p,0,1);}";
const MIX: &str = "uniform sampler2D plain,tables,steps,colours;out vec4 o;
int byte(float v){return int(v*255.+.5);}
int t(int v,int row){return byte(texelFetch(tables,ivec2(v,row),0).r);}
void main(){ivec2 p=ivec2(gl_FragCoord.xy);vec4 b=texelFetch(plain,p,0);vec3 s=texelFetch(steps,p,0).rgb,f=texelFetch(colours,p,0).rgb;
for(int i=0;i<3;i++){int n=min(byte(s[i])/21,6);if(n==6)b[i]=f[i];else if(n>0){int x=t(byte(b[i]),0),y=t(byte(f[i]),0);b[i]=float(t((2*(x*(6-n)+y*n)+6)/12,1))/255.;}}
o=vec4(b.rgb*b.a,b.a);}";
const BOX: &str = "layout(location=0)in vec4 box;layout(location=1)in vec4 colour;uniform vec2 size;out vec4 v;
void main(){vec2 p=(box.xy+box.zw*vec2(gl_VertexID&1,gl_VertexID>>1))/size*2.-1.;v=colour;gl_Position=vec4(p.x,-p.y,0,1);}";
const BOX_INK: &str = "in vec4 v;out vec4 o;void main(){o=v;}";
const TEXT: &str = "layout(location=0)in vec4 box;layout(location=1)in vec4 colour;layout(location=2)in vec2 from;
uniform vec2 size;out vec2 uv;flat out vec4 v;
void main(){vec2 k=vec2(gl_VertexID&1,gl_VertexID>>1);vec2 p=(box.xy+box.zw*k)/size*2.-1.;uv=from+box.zw*k;v=colour;gl_Position=vec4(p.x,-p.y,0,1);}";
const TEXT_INK: &str = "uniform sampler2D atlas;uniform bool colour;in vec2 uv;flat in vec4 v;out vec4 o;
void main(){vec4 s=texelFetch(atlas,ivec2(uv),0);if(s==vec4(0))discard;o=colour?v:s;}";

/// The side of the picture that holds every character once.
const ATLAS: i32 = 2048;
/// The texture units, in the order of the names in [`Painter::program`].
const NAMES: [&str; 5] = ["plain", "tables", "steps", "atlas", "colours"];

/// Where the next picture goes in an atlas: along the shelf, the shelf's top, and how high the shelf is.
#[derive(Clone, Copy, Default)]
struct Shelf(i32, i32, i32);

impl Shelf {
    fn room(&mut self, width: i32, height: i32) -> Option<(i32, i32)> {
        if self.0 + width > ATLAS {
            *self = Self(0, self.1 + self.2, 0);
        }
        if self.1 + height > ATLAS || width > ATLAS {
            return None;
        }
        let at = (self.0, self.1);
        *self = Self(self.0 + width, self.1, self.2.max(height));
        Some(at)
    }
}

/// Where a character stands in the atlas, and its box from the pen.
#[derive(Clone, Copy)]
struct Place {
    x: i32,
    y: i32,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    advance: i32,
}

/// WebKit mixes up the pictures that one canvas hands over in a row: WebKitGTK 2.54 went on showing the first one, or another
/// block's (dc-oknmw.1). There each picture is copied.
fn mixes_up() -> bool {
    web_sys::window()
        .and_then(|window| js_sys::Reflect::get(&window.navigator(), &"vendor".into()).ok()?.as_string())
        .is_some_and(|vendor| vendor.starts_with("Apple"))
}

pub(super) struct Painter {
    copies: bool,
    canvas: OffscreenCanvas,
    gl: Gl,
    mix: WebGlProgram,
    boxes: (WebGlProgram, WebGlVertexArrayObject, Option<WebGlUniformLocation>),
    text: (WebGlProgram, WebGlVertexArrayObject, Option<WebGlUniformLocation>, Option<WebGlUniformLocation>),
    /// The text program's atlas: the characters' or the drawings'.
    from: Option<WebGlUniformLocation>,
    atlas: WebGlTexture,
    places: BTreeMap<Font, BTreeMap<char, Place>>,
    shelf: Shelf,
    /// The atlas of the drawings, once there is one, with their places in it.
    drawings: Option<WebGlTexture>,
    drawn: BTreeMap<Drawing, (i32, i32)>,
    drawn_shelf: Shelf,
    /// The pictures boxes, steps and colours are drawn in, and their size.
    targets: Option<([WebGlFramebuffer; 3], [WebGlTexture; 3], (i32, i32))>,
    contrast: Option<u16>,
    /// The instances of one drawing: a box, a colour and a place in the atlas, 16 bytes each.
    instances: Vec<u8>,
}

fn short(out: &mut Vec<u8>, values: [i32; 4]) {
    values.iter().for_each(|&value| out.extend((value.clamp(i16::MIN.into(), i16::MAX.into()) as i16).to_le_bytes()));
}

impl Painter {
    /// `None` where the browser has no WebGL2, or draws it without a graphics chip, which is slower than the table. The
    /// checks of the painter itself take it `anyway`.
    pub fn new(anyway: bool) -> Option<Self> {
        let canvas = OffscreenCanvas::new(1, 1).ok()?;
        let options = js_sys::Object::new();
        for (name, value) in [("alpha", true), ("antialias", false), ("depth", false), ("failIfMajorPerformanceCaveat", !anyway)] {
            js_sys::Reflect::set(&options, &name.into(), &value.into()).ok()?;
        }
        let gl: Gl = canvas.get_context_with_context_options("webgl2", &options).ok()??.dyn_into().ok()?;
        let mix = Self::program(&gl, EVERYWHERE, MIX)?;
        let boxes = Self::program(&gl, BOX, BOX_INK)?;
        let text = Self::program(&gl, TEXT, TEXT_INK)?;
        let buffer = gl.create_buffer()?;
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&buffer));
        let instances = |attributes: u32| {
            let array = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(&array));
            gl.vertex_attrib_pointer_with_i32(0, 4, Gl::SHORT, false, 16, 0);
            gl.vertex_attrib_pointer_with_i32(1, 4, Gl::UNSIGNED_BYTE, true, 16, 8);
            if attributes > 2 {
                gl.vertex_attrib_pointer_with_i32(2, 2, Gl::SHORT, false, 16, 12);
            }
            for at in 0..attributes {
                gl.enable_vertex_attrib_array(at);
                gl.vertex_attrib_divisor(at, 1);
            }
            Some(array)
        };
        let (box_array, text_array) = (instances(2)?, instances(3)?);
        let size = |program: &WebGlProgram| gl.get_uniform_location(program, "size");
        let atlas = Self::texture(&gl, 3, ATLAS, ATLAS)?;
        Some(Self {
            copies: mixes_up(),
            boxes: (boxes.clone(), box_array, size(&boxes)),
            text: (text.clone(), text_array, size(&text), gl.get_uniform_location(&text, "colour")),
            from: gl.get_uniform_location(&text, "atlas"),
            mix, atlas, canvas, gl,
            places: BTreeMap::new(),
            shelf: Shelf::default(),
            drawings: None,
            drawn: BTreeMap::new(),
            drawn_shelf: Shelf::default(),
            targets: None,
            contrast: None,
            instances: Vec::new(),
        })
    }

    fn program(gl: &Gl, corners: &str, ink: &str) -> Option<WebGlProgram> {
        let program = gl.create_program()?;
        for (kind, text) in [(Gl::VERTEX_SHADER, corners), (Gl::FRAGMENT_SHADER, ink)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(&shader, &format!("{HEAD}{text}"));
            gl.compile_shader(&shader);
            gl.attach_shader(&program, &shader);
        }
        gl.link_program(&program);
        if !gl.get_program_parameter(&program, Gl::LINK_STATUS).as_bool()? {
            return None;
        }
        gl.use_program(Some(&program));
        for (unit, name) in (0..).zip(NAMES) {
            gl.uniform1i(gl.get_uniform_location(&program, name).as_ref(), unit);
        }
        Some(program)
    }

    fn texture(gl: &Gl, unit: u32, width: i32, height: i32) -> Option<WebGlTexture> {
        let texture = gl.create_texture()?;
        gl.active_texture(Gl::TEXTURE0 + unit);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&texture));
        gl.tex_storage_2d(Gl::TEXTURE_2D, 1, Gl::RGBA8, width, height);
        for filter in [Gl::TEXTURE_MIN_FILTER, Gl::TEXTURE_MAG_FILTER] {
            gl.tex_parameteri(Gl::TEXTURE_2D, filter, Gl::NEAREST as i32);
        }
        Some(texture)
    }

    fn upload(&self, unit: u32, at: (i32, i32), size: (i32, i32), pixels: &[u8]) -> Option<()> {
        self.gl.active_texture(Gl::TEXTURE0 + unit);
        self.gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            Gl::TEXTURE_2D, 0, at.0, at.1, size.0, size.1, Gl::RGBA, Gl::UNSIGNED_BYTE, Some(pixels)).ok()
    }

    /// The graphics chip was reset, by sleep or a new driver for one. This painter paints nothing more.
    pub fn lost(&self) -> bool {
        self.gl.is_context_lost()
    }

    /// Makes room for a picture of this size. `None` for one that the graphics chip cannot hold.
    fn fit(&mut self, width: i32, height: i32) -> Option<()> {
        let most = self.gl.get_parameter(Gl::MAX_TEXTURE_SIZE).ok()?.as_f64()? as i32;
        if width > most || height > most {
            return None;
        }
        if (self.canvas.width() as i32, self.canvas.height() as i32) != (width, height) {
            self.canvas.set_width(width as u32);
            self.canvas.set_height(height as u32);
        }
        if self.targets.as_ref().is_some_and(|(_, _, size)| size.0 >= width && size.1 >= height) {
            return Some(());
        }
        let mut size = (width, height);
        if let Some((frames, pictures, before)) = self.targets.take() {
            size = (width.max(before.0), height.max(before.1));
            frames.iter().for_each(|frame| self.gl.delete_framebuffer(Some(frame)));
            pictures.iter().for_each(|picture| self.gl.delete_texture(Some(picture)));
        }
        let make = |unit| {
            let texture = Self::texture(&self.gl, unit, size.0, size.1)?;
            let frame = self.gl.create_framebuffer()?;
            self.gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&frame));
            self.gl.framebuffer_texture_2d(Gl::FRAMEBUFFER, Gl::COLOR_ATTACHMENT0, Gl::TEXTURE_2D, Some(&texture), 0);
            Some((frame, texture))
        };
        let [(plain, a), (steps, b), (colours, c)] = [make(0)?, make(2)?, make(4)?];
        self.targets = Some(([plain, steps, colours], [a, b, c], size));
        Some(())
    }

    /// Where the character stands in the atlas; put there the first time.
    fn place(&mut self, characters: &Characters, font: &Font, character: char) -> Option<Place> {
        if let Some(place) = self.places.get(font).and_then(|places| places.get(&character)) {
            return Some(*place);
        }
        let (mut place, pixels) = characters.glyph(font, character, |glyph| (
            Place { x: 0, y: 0, left: glyph.left.into(), top: glyph.top.into(), width: glyph.width.into(), height: glyph.height.into(),
                advance: glyph.advance.into() },
            glyph.levels.iter().flat_map(|&[r, g, b]| [r * 21, g * 21, b * 21, 0]).collect::<Vec<u8>>(),
        ))?;
        if place.width > 0 {
            (place.x, place.y) = self.shelf.room(place.width, place.height)?;
            self.upload(3, (place.x, place.y), (place.width, place.height), &pixels)?;
        }
        self.places.entry(font.clone()).or_default().insert(character, place);
        Some(place)
    }

    /// Forgets which characters and drawings the two atlases hold.
    pub fn forget(&mut self) {
        self.places.clear();
        self.shelf = Shelf::default();
        self.drawn.clear();
        self.drawn_shelf = Shelf::default();
    }

    /// Where the drawing stands in its atlas; put there the first time. `None` for one that is not known yet.
    fn drawing(&mut self, drawing: &Drawing, pictures: &Pictures) -> Option<(i32, i32)> {
        if let Some(at) = self.drawn.get(drawing) {
            return Some(*at);
        }
        let pixels = pictures.pixels(drawing)?;
        if self.drawings.is_none() {
            self.drawings = Some(Self::texture(&self.gl, 5, ATLAS, ATLAS)?);
        }
        let at = self.drawn_shelf.room(drawing.width, drawing.height)?;
        self.upload(5, at, (drawing.width, drawing.height), &pixels)?;
        self.drawn.insert(drawing.clone(), at);
        Some(at)
    }

    /// The list's drawings as instances of the text program. One that the atlas has no room for, even alone, is left out.
    fn draw(&mut self, list: &List, pictures: &Pictures) -> Vec<u8> {
        let mut instances = Vec::new();
        for again in [false, true] {
            let mut full = false;
            for picture in &list.pictures {
                let Some((x, y)) = self.drawing(&picture.drawing, pictures) else {
                    full |= pictures.pixels(&picture.drawing).is_some();
                    continue;
                };
                let Some(at) = picture.at.within(picture.clip) else { continue };
                short(&mut instances, [at.0, at.1, at.2 - at.0, at.3 - at.1]);
                instances.extend([0; 4]);
                for value in [x + at.0 - picture.at.0, y + at.1 - picture.at.1] {
                    instances.extend((value as i16).to_le_bytes());
                }
            }
            if !full || again {
                break;
            }
            // Full of drawings that may not be shown any more: it starts again with those of this list.
            instances.clear();
            self.drawn.clear();
            self.drawn_shelf = Shelf::default();
        }
        instances
    }

    /// Fills [`Self::instances`] with the list's characters. `None` when the atlas has no room for one.
    fn set(&mut self, list: &List, characters: &Characters) -> Option<()> {
        self.instances.clear();
        for text in &list.texts {
            let mut pen = text.x;
            for character in text.text.chars() {
                let place = self.place(characters, &text.font, character)?;
                let whole = Bounds(pen + place.left, text.y + place.top, pen + place.left + place.width, text.y + place.top + place.height);
                pen += place.advance;
                let Some(at) = whole.within(text.clip) else { continue };
                let [r, g, b] = text.colour;
                short(&mut self.instances, [at.0, at.1, at.2 - at.0, at.3 - at.1]);
                self.instances.extend([r, g, b, 255]);
                for value in [place.x + at.0 - whole.0, place.y + at.1 - whole.1] {
                    self.instances.extend((value as i16).to_le_bytes());
                }
            }
        }
        Some(())
    }

    /// Paints `list` on `canvas`. `None` when the graphics chip gave up; the page then shows its table.
    pub fn paint(&mut self, list: &List, characters: &Characters, pictures: &Pictures, canvas: &HtmlCanvasElement) -> Option<()> {
        if list.width <= 0 || list.height <= 0 || self.gl.is_context_lost() {
            return None;
        }
        let contrast = characters.contrast().unwrap_or(1200);
        if self.contrast != Some(contrast) {
            if self.contrast.is_none() {
                Self::texture(&self.gl, 1, 256, 2)?;
            }
            let blend = Blend::new(f64::from(contrast) / 1000.);
            let table: Vec<u8> = blend.raised.iter().chain(&blend.lowered).flat_map(|&v| [v, 0, 0, 0]).collect();
            self.upload(1, (0, 0), (256, 2), &table)?;
            self.contrast = Some(contrast);
        }
        self.fit(list.width, list.height)?;
        if self.set(list, characters).is_none() {
            // Full of characters that may not be shown any more: it starts again with those of this list.
            self.gl.active_texture(Gl::TEXTURE0 + 3);
            self.gl.bind_texture(Gl::TEXTURE_2D, Some(&self.atlas));
            self.places.clear();
            self.shelf = Shelf::default();
            self.set(list, characters)?;
        }
        let text = std::mem::take(&mut self.instances);
        let drawings = self.draw(list, pictures);
        let boxes = |fills: &mut dyn Iterator<Item = (Bounds, Option<[u8; 3]>)>| {
            let mut boxes = Vec::new();
            for (Bounds(left, top, right, bottom), colour) in fills {
                short(&mut boxes, [left, top, right - left, bottom - top]);
                let [r, g, b] = colour.unwrap_or_default();
                boxes.extend([r, g, b, if colour.is_some() { 255 } else { 0 }, 0, 0, 0, 0]);
            }
            boxes
        };
        let under = boxes(&mut list.fills.iter().map(|fill| (fill.at, fill.colour)));
        let gl = &self.gl;
        let ([plain, steps, colours], _, _) = self.targets.as_ref()?;
        let whole = (list.width as f32, list.height as f32);
        gl.viewport(0, 0, list.width, list.height);
        gl.disable(Gl::BLEND);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(plain));
        gl.use_program(Some(&self.boxes.0));
        gl.uniform2f(self.boxes.2.as_ref(), whole.0, whole.1);
        gl.bind_vertex_array(Some(&self.boxes.1));
        gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, &under, Gl::STREAM_DRAW);
        gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, list.fills.len() as i32);
        if !drawings.is_empty() {
            gl.use_program(Some(&self.text.0));
            gl.uniform2f(self.text.2.as_ref(), whole.0, whole.1);
            gl.uniform1i(self.from.as_ref(), 5);
            gl.uniform1i(self.text.3.as_ref(), 0);
            gl.bind_vertex_array(Some(&self.text.1));
            gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, &drawings, Gl::STREAM_DRAW);
            gl.enable(Gl::BLEND);
            gl.blend_func(Gl::ONE, Gl::ONE_MINUS_SRC_ALPHA);
            gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, (drawings.len() / 16) as i32);
            gl.disable(Gl::BLEND);
            gl.uniform1i(self.from.as_ref(), 3);
        }
        if !list.buttons.is_empty() {
            let over = boxes(&mut list.buttons.iter().map(|fill| (fill.at, fill.colour)));
            gl.use_program(Some(&self.boxes.0));
            gl.bind_vertex_array(Some(&self.boxes.1));
            gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, &over, Gl::STREAM_DRAW);
            gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, list.buttons.len() as i32);
        }
        let count = (text.len() / 16) as i32;
        gl.use_program(Some(&self.text.0));
        gl.uniform2f(self.text.2.as_ref(), whole.0, whole.1);
        gl.bind_vertex_array(Some(&self.text.1));
        gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, &text, Gl::STREAM_DRAW);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(steps));
        gl.clear_color(0., 0., 0., 0.);
        gl.clear(Gl::COLOR_BUFFER_BIT);
        gl.uniform1i(self.text.3.as_ref(), 0);
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::ONE, Gl::ONE);
        gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, count);
        gl.disable(Gl::BLEND);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(colours));
        gl.uniform1i(self.text.3.as_ref(), 1);
        gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, count);
        if !list.buttons.is_empty() {
            // No text over a button.
            gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(steps));
            gl.use_program(Some(&self.boxes.0));
            gl.bind_vertex_array(Some(&self.boxes.1));
            gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, &boxes(&mut list.buttons.iter().map(|fill| (fill.at, None))), Gl::STREAM_DRAW);
            gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, list.buttons.len() as i32);
        }
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        gl.use_program(Some(&self.mix));
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        self.instances = text;
        for (now, wanted, set) in [
            (canvas.width(), list.width as u32, HtmlCanvasElement::set_width as fn(&HtmlCanvasElement, u32)),
            (canvas.height(), list.height as u32, HtmlCanvasElement::set_height),
        ] {
            if now != wanted {
                set(canvas, wanted);
            }
        }
        if self.copies {
            let screen: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
            screen.set_global_composite_operation("copy").ok()?;
            return screen.draw_image_with_offscreen_canvas(&self.canvas, 0., 0.).ok();
        }
        let picture: ImageBitmap = self.canvas.transfer_to_image_bitmap().ok()?;
        let screen: ImageBitmapRenderingContext = canvas.get_context("bitmaprenderer").ok()??.dyn_into().ok()?;
        screen.transfer_from_image_bitmap(&picture);
        Some(())
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        // The browser keeps only a few of these at a time, and gives them back late by itself.
        if let Ok(Some(ending)) = self.gl.get_extension("WEBGL_lose_context")
            && let Ok(lose) = js_sys::Reflect::get(&ending, &JsValue::from_str("loseContext"))
            && let Some(lose) = lose.dyn_ref::<js_sys::Function>()
        {
            let _ = lose.call0(&ending);
        }
    }
}
