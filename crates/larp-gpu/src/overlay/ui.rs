//! The settings menu (F10) and the performance card (F9) drawn as cards:
//! smooth text in a real typeface (Inter, `fonts/`, with every letter the
//! launcher's languages need), rounded corners, a glowing selected row,
//! sliders and switches. Everything here is plain arithmetic on a pixel
//! buffer, so it runs on the processor like the grid panels do, and it has
//! no tie to Direct3D: the pictures can be made and checked anywhere.
//!
//! A card is drawn with coverage (alpha) at its rounded edges and in its
//! glass. [`Canvas::flatten`] lays it over one colour for a back buffer
//! that is copied into as it stands.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

// ---------------------------------------------------------------------------
// What a card shows
// ---------------------------------------------------------------------------

/// When a setting's change shows: the coloured tag under its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    /// At once ("Live").
    Now,
    /// At once, but the picture is built again ("Resets frame").
    Reset,
    /// At the next start.
    Later,
    /// Fixed elsewhere (the environment).
    Fixed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    pub text: String,
    pub kind: TagKind,
}

/// The right-hand side of a row.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// One of a list, stepped with left and right: drawn between arrows.
    Choice(String),
    /// A position on a track, 0 to 1, with an optional mark (the game's
    /// own value) and the value's text after it.
    Slider { at: f32, mark: Option<f32>, text: String },
    /// On or off.
    Switch(bool),
    /// Text with no arrows (a value that cannot be changed here, or a key).
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub label: String,
    pub tag: Option<Tag>,
    pub value: Value,
    pub selected: bool,
    /// Being changed: the value is drawn brighter and its arrows lit.
    pub editing: bool,
}

/// A line of text in a colour of the card's.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub text: String,
    pub kind: TagKind,
}

/// The settings menu as one card.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    /// Small capitals over the title.
    pub eyebrow: String,
    pub title: String,
    /// Under the title, on the left (the output) and right (the rate).
    pub subtitle: String,
    pub stat: String,
    /// The two-way switch beside the title and which side is on.
    pub mode: Option<([String; 2], usize)>,
    /// What limits the frame rate, with a dot of its colour.
    pub limiter: Option<(String, [u8; 3])>,
    pub tabs: Vec<String>,
    pub tab: usize,
    /// The rows shown (the caller scrolls), and where they stand in the
    /// whole list: the first one's index and the list's length.
    pub items: Vec<Item>,
    pub first: usize,
    pub total: usize,
    /// The box under the rows: a heading, its text, and lines in colour
    /// (when the change shows, what this run uses, a note).
    pub about_title: String,
    pub about: String,
    pub notes: Vec<Note>,
    pub buttons: Vec<String>,
    /// Key hints: the key, then what it does.
    pub keys: Vec<(String, String)>,
}

/// The performance card (F9).
#[derive(Debug, Clone, PartialEq)]
pub struct Hud {
    /// The title's rate, and the rate shown with frame generation.
    pub fps: Option<f32>,
    pub shown_fps: Option<f32>,
    /// The frame time, written for the player's language (`19,6 ms`).
    pub frame: Option<String>,
    /// Small labels under the rate, each with its colour.
    pub chips: Vec<(String, [u8; 3])>,
    /// Frame times (ms), oldest first, and which of them are hitches.
    pub graph: Vec<(f32, bool)>,
    /// Up to three figures under the graph: label, value, colour of value.
    pub stats: Vec<(String, String, Option<[u8; 3]>)>,
    /// Bars: label, value text, how full (0 to 1), colour, and a mark.
    pub meters: Vec<(String, String, f32, [u8; 3], Option<f32>)>,
    /// Lines of label and value under the bars (the expanded card).
    pub lines: Vec<(String, String, Option<[u8; 3]>)>,
    /// The line at the bottom, with a dot of its colour.
    pub footer: Option<(String, [u8; 3])>,
}

// ---------------------------------------------------------------------------
// Colours
// ---------------------------------------------------------------------------

/// Colours in straight (not premultiplied) RGBA, 0 to 1.
type Rgba = [f32; 4];

const fn rgb(r: u8, g: u8, b: u8) -> [u8; 3] {
    [r, g, b]
}

fn rgba(c: [u8; 3], a: f32) -> Rgba {
    [f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0, a]
}

/// The card's colours: glass, lines, text, and the tags'.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// The glass and how much of it covers what is under it.
    pub glass: [u8; 3],
    pub glass_alpha: f32,
    pub text: [u8; 3],
    pub muted: [u8; 3],
    pub subtle: [u8; 3],
    /// The selected row's glow and the eyebrow.
    pub accent: [u8; 3],
    /// The selected tab's underline.
    pub mark: [u8; 3],
    pub now: [u8; 3],
    pub reset: [u8; 3],
    pub later: [u8; 3],
}

pub const THEME: Theme = Theme {
    glass: rgb(0x10, 0x14, 0x1e),
    glass_alpha: 0.72,
    text: rgb(0xf4, 0xf6, 0xfb),
    muted: rgb(0xaa, 0xb1, 0xc2),
    subtle: rgb(0x7b, 0x83, 0x96),
    accent: rgb(0x2d, 0xd4, 0xbf),
    mark: rgb(0xf4, 0x3f, 0x5e),
    now: rgb(0x34, 0xd3, 0x99),
    reset: rgb(0x60, 0xa5, 0xfa),
    later: rgb(0xfb, 0xbf, 0x24),
};

impl Theme {
    fn tag(&self, kind: TagKind) -> [u8; 3] {
        match kind {
            TagKind::Now => self.now,
            TagKind::Reset => self.reset,
            TagKind::Later => self.later,
            TagKind::Fixed => self.subtle,
        }
    }
}

/// The colours the launcher's charts use, for the F9 card's figures.
pub const GPU: [u8; 3] = rgb(0x10, 0xb9, 0x81);
pub const CPU: [u8; 3] = rgb(0x38, 0xbd, 0xf8);
pub const VRAM: [u8; 3] = rgb(0xa7, 0x8b, 0xfa);

// ---------------------------------------------------------------------------
// Type
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    SemiBold,
    Bold,
}

fn fonts() -> &'static [fontdue::Font; 3] {
    static FONTS: OnceLock<[fontdue::Font; 3]> = OnceLock::new();
    FONTS.get_or_init(|| {
        let load = |bytes: &'static [u8]| {
            fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).expect("the bundled font parses")
        };
        [
            load(include_bytes!("fonts/Inter-Regular.ttf")),
            load(include_bytes!("fonts/Inter-SemiBold.ttf")),
            load(include_bytes!("fonts/Inter-Bold.ttf")),
        ]
    })
}

fn font(weight: Weight) -> &'static fontdue::Font {
    &fonts()[weight as usize]
}

/// A glyph drawn: where its box starts from the pen (x right, y up from
/// the baseline to the box's bottom), its size, and its coverage.
struct Glyph {
    xmin: i32,
    ymin: i32,
    width: usize,
    height: usize,
    advance: f32,
    coverage: Vec<u8>,
}

/// Glyphs drawn so far, by weight, character and size in 1/64 pixels. A
/// menu uses a few hundred; they are kept for the process's life.
fn glyph<R>(weight: Weight, c: char, size: f32, with: impl FnOnce(&Glyph) -> R) -> R {
    static CACHE: Mutex<Option<HashMap<(Weight, char, u32), Glyph>>> = Mutex::new(None);
    let key = (weight, c, (size * 64.0).round() as u32);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = cache.get_or_insert_with(HashMap::new);
    let g = map.entry(key).or_insert_with(|| {
        let (m, coverage) = font(weight).rasterize(c, size);
        Glyph {
            xmin: m.xmin,
            ymin: m.ymin,
            width: m.width,
            height: m.height,
            advance: m.advance_width,
            coverage,
        }
    });
    with(g)
}

fn kern(weight: Weight, a: char, b: char, size: f32) -> f32 {
    font(weight).horizontal_kern(a, b, size).unwrap_or(0.0)
}

/// A run of text in one size and weight.
#[derive(Clone, Copy)]
struct Style {
    size: f32,
    weight: Weight,
    /// Extra space after each letter, in pixels.
    tracking: f32,
}

impl Style {
    const fn new(size: f32, weight: Weight) -> Self {
        Self { size, weight, tracking: 0.0 }
    }
    fn scaled(self, s: f32) -> Self {
        Self { size: self.size * s, weight: self.weight, tracking: self.tracking * s }
    }
}

/// The width of `text` in pixels.
fn measure(text: &str, style: Style) -> f32 {
    let mut width = 0.0;
    let mut previous = None;
    for c in text.chars() {
        if let Some(p) = previous {
            width += kern(style.weight, p, c, style.size);
        }
        width += glyph(style.weight, c, style.size, |g| g.advance) + style.tracking;
        previous = Some(c);
    }
    width - if previous.is_some() { style.tracking } else { 0.0 }
}

/// `text` cut to `width` with an ellipsis.
fn fit(text: &str, style: Style, width: f32) -> String {
    if measure(text, style) <= width {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let cut: String = chars.iter().collect::<String>().trim_end().to_owned() + "…";
        if measure(&cut, style) <= width {
            return cut;
        }
    }
    String::new()
}

/// `text` in lines no wider than `width`, broken at spaces.
fn wrap(text: &str, style: Style, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let trial = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if measure(&trial, style) <= width || line.is_empty() {
            line = trial;
        } else {
            lines.push(std::mem::take(&mut line));
            line = word.to_owned();
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// ---------------------------------------------------------------------------
// The canvas
// ---------------------------------------------------------------------------

/// Pixels in premultiplied RGBA, 0 to 1, rows top to bottom.
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pixels: Vec<[f32; 4]>,
}

/// A paint for a shape: one colour, or one fading into another downwards.
#[derive(Clone, Copy)]
enum Paint {
    Solid(Rgba),
    Down(Rgba, Rgba),
}

/// A box with rounded corners, in pixels.
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
}

impl Rect {
    fn new(x: f32, y: f32, w: f32, h: f32, r: f32) -> Self {
        Self { x, y, w, h, r: r.min(w / 2.0).min(h / 2.0).max(0.0) }
    }

    /// The signed distance from the box's edge (negative inside).
    fn distance(&self, px: f32, py: f32) -> f32 {
        let (cx, cy) = (self.x + self.w / 2.0, self.y + self.h / 2.0);
        let qx = (px - cx).abs() - (self.w / 2.0 - self.r);
        let qy = (py - cy).abs() - (self.h / 2.0 - self.r);
        let outside = qx.max(0.0).hypot(qy.max(0.0));
        outside + qx.max(qy).min(0.0) - self.r
    }
}

fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, pixels: vec![[0.0; 4]; (width * height) as usize] }
    }

    /// Lays `colour` (straight alpha) times `amount` over the pixel.
    fn blend(&mut self, x: i32, y: i32, colour: Rgba, amount: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 || amount <= 0.0 {
            return;
        }
        let a = (colour[3] * amount).clamp(0.0, 1.0);
        let p = &mut self.pixels[(y as u32 * self.width + x as u32) as usize];
        for n in 0..3 {
            p[n] = colour[n] * a + p[n] * (1.0 - a);
        }
        p[3] = a + p[3] * (1.0 - a);
    }

    /// The pixels a shape can touch: its box grown by `spread`.
    fn span(&self, r: &Rect, spread: f32) -> (i32, i32, i32, i32) {
        let x0 = (r.x - spread).floor().max(0.0) as i32;
        let y0 = (r.y - spread).floor().max(0.0) as i32;
        let x1 = ((r.x + r.w + spread).ceil() as i32).min(self.width as i32);
        let y1 = ((r.y + r.h + spread).ceil() as i32).min(self.height as i32);
        (x0, y0, x1, y1)
    }

    fn fill(&mut self, r: Rect, paint: Paint) {
        let (x0, y0, x1, y1) = self.span(&r, 1.0);
        for y in y0..y1 {
            let colour = match paint {
                Paint::Solid(c) => c,
                Paint::Down(top, bottom) => {
                    let t = ((y as f32 + 0.5 - r.y) / r.h.max(1.0)).clamp(0.0, 1.0);
                    std::array::from_fn(|n| top[n] + (bottom[n] - top[n]) * t)
                }
            };
            for x in x0..x1 {
                let c = coverage(r.distance(x as f32 + 0.5, y as f32 + 0.5));
                self.blend(x, y, colour, c);
            }
        }
    }

    /// A line `width` wide just inside the box's edge.
    fn stroke(&mut self, r: Rect, width: f32, colour: Rgba) {
        let (x0, y0, x1, y1) = self.span(&r, 1.0);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = r.distance(x as f32 + 0.5, y as f32 + 0.5);
                let c = coverage(d) - coverage(d + width);
                self.blend(x, y, colour, c);
            }
        }
    }

    /// A soft light around the box, fading over `spread` pixels outside it.
    fn glow(&mut self, r: Rect, spread: f32, colour: Rgba) {
        let (x0, y0, x1, y1) = self.span(&r, spread);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = r.distance(x as f32 + 0.5, y as f32 + 0.5);
                if d > 0.0 && d < spread {
                    let t = 1.0 - d / spread;
                    self.blend(x, y, colour, t * t);
                }
            }
        }
    }

    /// A triangle pointing left or right, `w` wide and `h` high.
    fn arrow(&mut self, x: f32, cy: f32, w: f32, h: f32, right: bool, colour: Rgba) {
        // Supersampled, four by four, for smooth edges.
        let (x0, x1) = (x.floor() as i32, (x + w).ceil() as i32);
        let (y0, y1) = ((cy - h / 2.0).floor() as i32, (cy + h / 2.0).ceil() as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                let mut hits = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let fx = px as f32 + (sx as f32 + 0.5) / 4.0 - x;
                        let fy = py as f32 + (sy as f32 + 0.5) / 4.0 - cy;
                        let along = if right { fx } else { w - fx };
                        if (0.0..=w).contains(&along) && fy.abs() <= h / 2.0 * (1.0 - along / w) {
                            hits += 1;
                        }
                    }
                }
                self.blend(px, py, colour, hits as f32 / 16.0);
            }
        }
    }

    /// Draws `text` from `x` with its baseline at `baseline`; returns its width.
    fn text(&mut self, x: f32, baseline: f32, text: &str, style: Style, colour: Rgba) -> f32 {
        let mut pen = x;
        let mut previous = None;
        for c in text.chars() {
            if let Some(p) = previous {
                pen += kern(style.weight, p, c, style.size);
            }
            let advance = glyph(style.weight, c, style.size, |g| {
                // Whole pixels for the box, so the coverage lands as drawn.
                let left = (pen + g.xmin as f32).round() as i32;
                let top = (baseline - g.ymin as f32 - g.height as f32).round() as i32;
                for gy in 0..g.height {
                    for gx in 0..g.width {
                        let cover = f32::from(g.coverage[gy * g.width + gx]) / 255.0;
                        if cover > 0.0 {
                            self.blend(left + gx as i32, top + gy as i32, colour, cover);
                        }
                    }
                }
                g.advance
            });
            pen += advance + style.tracking;
            previous = Some(c);
        }
        pen - x
    }

    /// Text ending at `right`.
    fn text_right(&mut self, right: f32, baseline: f32, text: &str, style: Style, colour: Rgba) -> f32 {
        let width = measure(text, style);
        self.text(right - width, baseline, text, style, colour);
        width
    }

    /// The picture laid over `under`, straight RGB.
    pub fn flatten(&self, under: [u8; 3]) -> Vec<[u8; 3]> {
        let under = rgba(under, 1.0);
        self.pixels
            .iter()
            .map(|p| {
                std::array::from_fn(|n| ((p[n] + under[n] * (1.0 - p[3])) * 255.0).round().clamp(0.0, 255.0) as u8)
            })
            .collect()
    }

    /// The picture as premultiplied RGBA bytes (for a pass that lays it
    /// over the frame itself).
    pub fn premultiplied(&self) -> Vec<[u8; 4]> {
        self.pixels.iter().map(|p| p.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)).collect()
    }
}

// ---------------------------------------------------------------------------
// The menu card
// ---------------------------------------------------------------------------

/// The menu's measures before scaling, in pixels at 1080 rows.
mod m {
    pub const WIDTH: f32 = 392.0;
    pub const PAD: f32 = 15.0;
    pub const RADIUS: f32 = 16.0;
    pub const ROW: f32 = 40.0;
    pub const TABS: f32 = 30.0;
}

const EYEBROW: Style = Style { size: 9.5, weight: Weight::Bold, tracking: 1.0 };
const TITLE: Style = Style::new(20.0, Weight::Bold);
const SMALL: Style = Style::new(10.5, Weight::Regular);
const SMALL_BOLD: Style = Style::new(10.5, Weight::SemiBold);
const TAB: Style = Style::new(11.0, Weight::SemiBold);
const LABEL: Style = Style::new(12.5, Weight::SemiBold);
const TAG: Style = Style::new(9.5, Weight::SemiBold);
const VALUE: Style = Style::new(12.0, Weight::SemiBold);
const SEGMENT: Style = Style::new(11.0, Weight::Regular);
const ABOUT_TITLE: Style = Style::new(12.0, Weight::Bold);
const KEY: Style = Style::new(9.0, Weight::Bold);
const BUTTON: Style = Style::new(10.0, Weight::SemiBold);

/// Where the parts of a laid out menu are, before scaling, for the mouse.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuLayout {
    pub width: f32,
    pub height: f32,
    /// Each shown row's top and bottom.
    pub rows: Vec<(f32, f32)>,
    /// A slider's track: its row, and its left and right ends.
    pub tracks: Vec<(usize, f32, f32)>,
}

fn about_lines(menu: &Menu, width: f32) -> Vec<String> {
    let mut lines = wrap(&menu.about, SMALL, width);
    lines.truncate(3);
    lines
}

/// Lays the menu out at scale 1: its size and where the rows are.
pub fn layout(menu: &Menu) -> MenuLayout {
    let inner = m::WIDTH - 2.0 * m::PAD;
    let mut y = 13.0 + 12.0 + 26.0 + 16.0; // eyebrow, title, subtitle
    if menu.limiter.is_some() {
        y += 26.0;
    }
    y += 8.0 + m::TABS + 6.0;
    let mut rows = Vec::new();
    let mut tracks = Vec::new();
    for (i, item) in menu.items.iter().enumerate() {
        rows.push((y, y + m::ROW));
        if let Value::Slider { .. } = item.value {
            let right = m::PAD + inner - 12.0 - 52.0 - 9.0;
            tracks.push((i, right - 112.0, right));
        }
        y += m::ROW;
    }
    y += 10.0;
    let about = 8.0 + 16.0 + about_lines(menu, inner - 24.0).len() as f32 * 14.0 + menu.notes.len() as f32 * 14.0 + 8.0;
    y += about;
    if !menu.buttons.is_empty() {
        y += 8.0 + 26.0;
    }
    if !menu.keys.is_empty() {
        y += 9.0 + 18.0;
    }
    y += 11.0;
    MenuLayout { width: m::WIDTH, height: y, rows, tracks }
}

/// Draws the menu at `scale` (pixels per unit), glass and all.
pub fn draw_menu(menu: &Menu, scale: f32, theme: &Theme) -> Canvas {
    let lay = layout(menu);
    let s = scale;
    let (width, height) = ((lay.width * s).round() as u32, (lay.height * s).round() as u32);
    let mut c = Canvas::new(width.max(1), height.max(1));
    let t = theme;
    let st = |style: Style| style.scaled(s);
    let white = |a: f32| rgba([255, 255, 255], a);
    let black = |a: f32| rgba([0, 0, 0], a);

    // The glass, a faint light along its top, and its edge.
    let card = Rect::new(0.0, 0.0, width as f32, height as f32, m::RADIUS * s);
    c.fill(card, Paint::Down(rgba(t.glass, t.glass_alpha), rgba(t.glass, (t.glass_alpha + 0.08).min(1.0))));
    c.stroke(card, 1.0_f32.max(s), white(0.09));

    let x0 = m::PAD * s;
    let right = width as f32 - m::PAD * s;
    let inner = right - x0;

    // Eyebrow, title, the mode switch, the subtitle.
    let mut y = 13.0 * s;
    c.text(x0, y + 9.0 * s, &menu.eyebrow.to_uppercase(), st(EYEBROW), rgba(t.accent, 1.0));
    y += 12.0 * s;
    c.text(x0, y + 20.0 * s, &menu.title, st(TITLE), rgba(t.text, 1.0));
    if let Some((names, on)) = &menu.mode {
        let pad = 13.0 * s;
        let widths = names.each_ref().map(|n| measure(n, st(SEGMENT)) + 2.0 * pad);
        let h = 22.0 * s;
        let total = widths[0] + widths[1] + 4.0 * s;
        let outer = Rect::new(right - total, y + 2.0 * s, total, h + 4.0 * s, (h + 4.0 * s) / 2.0);
        c.fill(outer, Paint::Solid(black(0.28)));
        c.stroke(outer, 1.0, white(0.08));
        let mut x = outer.x + 2.0 * s;
        for (i, name) in names.iter().enumerate() {
            let seg = Rect::new(x, outer.y + 2.0 * s, widths[i], h, h / 2.0);
            if i == *on {
                c.fill(seg, Paint::Solid(white(0.14)));
                c.stroke(seg, 1.0, white(0.16));
            }
            let colour = if i == *on { rgba(t.text, 1.0) } else { rgba(t.muted, 1.0) };
            c.text(x + pad, seg.y + h / 2.0 + 4.0 * s, name, st(SEGMENT), colour);
            x += widths[i];
        }
    }
    y += 26.0 * s;
    c.text(x0, y + 10.0 * s, &menu.subtitle, st(SMALL), rgba(t.muted, 1.0));
    c.text_right(right, y + 10.0 * s, &menu.stat, st(SMALL_BOLD), rgba(t.text, 1.0));
    y += 16.0 * s;

    if let Some((text, dot)) = &menu.limiter {
        let r = Rect::new(x0, y + 4.0 * s, inner, 22.0 * s, 8.0 * s);
        c.fill(r, Paint::Solid(white(0.04)));
        c.stroke(r, 1.0, white(0.07));
        c.fill(Rect::new(x0 + 10.0 * s, r.y + 8.0 * s, 6.0 * s, 6.0 * s, 3.0 * s), Paint::Solid(rgba(*dot, 1.0)));
        let text = fit(text, st(SMALL), inner - 30.0 * s);
        c.text(x0 + 22.0 * s, r.y + 15.0 * s, &text, st(SMALL), rgba(t.muted, 1.0));
        y += 26.0 * s;
    }

    // The tabs, spread over the bar.
    y += 8.0 * s;
    let bar = Rect::new(x0, y, inner, m::TABS * s, 12.0 * s);
    c.fill(bar, Paint::Solid(black(0.22)));
    if !menu.tabs.is_empty() {
        let pad = 7.0 * s;
        let widths: Vec<f32> = menu.tabs.iter().map(|n| measure(n, st(TAB)) + 2.0 * pad).collect();
        let free = (inner - 6.0 * s - widths.iter().sum::<f32>()).max(0.0);
        let gap = if menu.tabs.len() > 1 { free / (menu.tabs.len() - 1) as f32 } else { 0.0 };
        let mut x = x0 + 3.0 * s;
        for (i, name) in menu.tabs.iter().enumerate() {
            let tab = Rect::new(x, y + 3.0 * s, widths[i], (m::TABS - 6.0) * s, 9.0 * s);
            let on = i == menu.tab;
            if on {
                c.fill(tab, Paint::Solid(white(0.08)));
                let line = widths[i] * 0.4;
                c.fill(
                    Rect::new(tab.x + (widths[i] - line) / 2.0, tab.y + tab.h - 3.0 * s, line, 2.0 * s, 1.0 * s),
                    Paint::Solid(rgba(t.mark, 1.0)),
                );
            }
            c.text(x + pad, tab.y + 15.0 * s, name, st(TAB), rgba(t.text, if on { 1.0 } else { 0.72 }));
            x += widths[i] + gap;
        }
    }
    y += (m::TABS + 6.0) * s;

    // The rows.
    let rows_top = y;
    let row_h = m::ROW * s;
    for (i, item) in menu.items.iter().enumerate() {
        let top = rows_top + i as f32 * row_h;
        let next_selected = menu.items.get(i + 1).is_some_and(|n| n.selected);
        if item.selected {
            let r = Rect::new(x0, top + 1.0 * s, inner, row_h - 2.0 * s, 11.0 * s);
            c.glow(r, 12.0 * s, rgba(t.accent, 0.30));
            c.fill(r, Paint::Down(rgba([0x14, 0x80, 0x7c], 0.70), rgba([0x0f, 0x62, 0x62], 0.66)));
            c.stroke(r, 1.5 * s, rgba([0x5e, 0xea, 0xd4], 0.95));
            c.stroke(Rect::new(r.x + 1.5 * s, r.y + 1.5 * s, r.w - 3.0 * s, r.h - 3.0 * s, r.r), 1.0, white(0.08));
        } else if !next_selected && i + 1 < menu.items.len() {
            c.fill(Rect::new(x0, top + row_h - 1.0, inner, 1.0_f32.max(s * 0.75), 0.0), Paint::Solid(white(0.08)));
        }
        let lx = x0 + 12.0 * s;
        let value_right = right - 12.0 * s;
        // Room for the label: what the value leaves.
        let value_width = match &item.value {
            Value::Choice(v) => measure(v, st(VALUE)) + 36.0 * s,
            Value::Slider { .. } => (112.0 + 9.0 + 52.0) * s,
            Value::Switch(_) => 34.0 * s,
            Value::Text(v) => measure(v, st(VALUE)),
        };
        let label = fit(&item.label, st(LABEL), (value_right - value_width - 12.0 * s - lx).max(20.0 * s));
        let has_tag = item.tag.is_some();
        let base = if has_tag { top + 18.0 * s } else { top + 24.0 * s };
        c.text(lx, base, &label, st(LABEL), rgba(t.text, 1.0));
        if let Some(tag) = &item.tag {
            let colour = rgba(t.tag(tag.kind), 1.0);
            let dot = 4.0 * s;
            c.fill(Rect::new(lx, top + 26.0 * s, dot, dot, dot / 2.0), Paint::Solid(colour));
            c.text(lx + 8.0 * s, top + 31.0 * s, &tag.text, st(TAG), colour);
        }
        let mid = top + row_h / 2.0;
        let value_base = mid + 4.5 * s;
        let bright = if item.selected || item.editing { 1.0 } else { 0.92 };
        match &item.value {
            Value::Choice(v) => {
                let aw = 6.0 * s;
                let ah = 9.0 * s;
                let arrow_alpha = if item.editing { 1.0 } else if item.selected { 0.95 } else { 0.8 };
                c.arrow(value_right - aw, mid, aw, ah, true, rgba(t.text, arrow_alpha));
                let w = c.text_right(value_right - aw - 9.0 * s, value_base, v, st(VALUE), rgba(t.text, bright));
                c.arrow(value_right - aw - 18.0 * s - w - aw, mid, aw, ah, false, rgba(t.text, arrow_alpha));
                if item.editing {
                    let r = Rect::new(value_right - w - 2.0 * aw - 26.0 * s, mid - 11.0 * s, w + 2.0 * aw + 30.0 * s, 22.0 * s, 11.0 * s);
                    c.stroke(r, 1.0, rgba(t.text, 0.5));
                }
            }
            Value::Slider { at, mark, text } => {
                let text_left = value_right - 52.0 * s;
                c.text(text_left, value_base, text, st(Style::new(12.0, Weight::Regular)), rgba(t.text, bright));
                let (tl, tr) = (text_left - 9.0 * s - 112.0 * s, text_left - 9.0 * s);
                let track = Rect::new(tl, mid - 1.5 * s, tr - tl, 3.0 * s, 1.5 * s);
                c.fill(track, Paint::Solid(white(0.14)));
                let x = tl + (tr - tl) * at.clamp(0.0, 1.0);
                c.fill(Rect::new(tl, track.y, x - tl, track.h, track.r), Paint::Solid(white(0.55)));
                if let Some(mark) = mark {
                    let mx = tl + (tr - tl) * mark.clamp(0.0, 1.0);
                    c.fill(Rect::new(mx - 0.75 * s, mid - 6.5 * s, 1.5 * s, 13.0 * s, 0.0), Paint::Solid(white(0.6)));
                }
                let knob = 13.0 * s;
                let k = Rect::new(x - knob / 2.0, mid - knob / 2.0, knob, knob, knob / 2.0);
                c.glow(k, 3.0 * s, black(0.35));
                c.fill(k, Paint::Solid(white(1.0)));
                if item.editing {
                    c.stroke(Rect::new(k.x - 3.0 * s, k.y - 3.0 * s, k.w + 6.0 * s, k.h + 6.0 * s, k.r + 3.0 * s), 1.5 * s, rgba(t.accent, 0.9));
                }
            }
            Value::Switch(on) => {
                let (w, h) = (34.0 * s, 19.0 * s);
                let r = Rect::new(value_right - w, mid - h / 2.0, w, h, h / 2.0);
                if *on {
                    c.fill(r, Paint::Solid(rgba(t.now, 1.0)));
                } else {
                    c.fill(r, Paint::Solid(white(0.12)));
                    c.stroke(r, 1.0, white(0.16));
                }
                let k = 13.0 * s;
                let kx = if *on { r.x + w - k - 3.0 * s } else { r.x + 3.0 * s };
                c.fill(Rect::new(kx, mid - k / 2.0, k, k, k / 2.0), Paint::Solid(if *on { white(1.0) } else { rgba([0xd4, 0xd8, 0xe2], 1.0) }));
            }
            Value::Text(v) => {
                c.text_right(value_right, value_base, v, st(VALUE), rgba(t.muted, 1.0));
            }
        }
    }
    // A thin scroll bar when the list is longer than the rows shown.
    let shown = menu.items.len();
    if menu.total > shown && shown > 0 {
        let track_h = shown as f32 * row_h;
        let h = (track_h * shown as f32 / menu.total as f32).max(16.0 * s);
        let at = rows_top + (track_h - h) * menu.first as f32 / (menu.total - shown) as f32;
        c.fill(Rect::new(right + 5.0 * s, at, 3.0 * s, h, 1.5 * s), Paint::Solid(white(0.22)));
    }
    y = rows_top + shown as f32 * row_h + 10.0 * s;

    // The about box.
    let lines = about_lines(menu, (inner - 24.0 * s) / s);
    let box_h = (8.0 + 16.0 + lines.len() as f32 * 14.0 + menu.notes.len() as f32 * 14.0 + 8.0) * s;
    let about = Rect::new(x0, y, inner, box_h, 11.0 * s);
    c.fill(about, Paint::Solid(black(0.25)));
    c.stroke(about, 1.0, white(0.08));
    let ax = x0 + 12.0 * s;
    let mut ay = y + 8.0 * s + 12.0 * s;
    c.text(ax, ay, &menu.about_title, st(ABOUT_TITLE), rgba(t.text, 1.0));
    if menu.total > 0 {
        let position = format!("{}/{}", menu.first + menu.items.iter().position(|i| i.selected).unwrap_or(0) + 1, menu.total);
        c.text_right(right - 12.0 * s, ay, &position, st(SMALL), rgba(t.subtle, 1.0));
    }
    for line in &lines {
        ay += 14.0 * s;
        c.text(ax, ay, line, st(SMALL), rgba(t.muted, 1.0));
    }
    for note in &menu.notes {
        ay += 14.0 * s;
        let text = fit(&note.text, st(SMALL), inner - 24.0 * s);
        c.text(ax, ay, &text, st(SMALL), rgba(t.tag(note.kind), 1.0));
    }
    y += box_h;

    // The buttons.
    if !menu.buttons.is_empty() {
        y += 8.0 * s;
        let n = menu.buttons.len() as f32;
        let gap = 8.0 * s;
        let w = (inner - gap * (n - 1.0)) / n;
        for (i, name) in menu.buttons.iter().enumerate() {
            let r = Rect::new(x0 + i as f32 * (w + gap), y, w, 26.0 * s, 13.0 * s);
            c.fill(r, Paint::Solid(white(0.04)));
            c.stroke(r, 1.0, white(0.16));
            let style = st(BUTTON);
            let text = fit(name, style, w - 14.0 * s);
            let tw = measure(&text, style);
            c.text(r.x + (w - tw) / 2.0, r.y + 16.5 * s, &text, style, rgba(t.text, 1.0));
        }
        y += 26.0 * s;
    }

    // The key hints, spread over the width.
    if !menu.keys.is_empty() {
        y += 9.0 * s;
        let pad = 5.0 * s;
        let parts: Vec<(f32, f32)> = menu
            .keys
            .iter()
            .map(|(key, what)| (measure(key, st(KEY)) + 2.0 * pad, measure(what, st(SMALL))))
            .collect();
        let used: f32 = parts.iter().map(|(k, w)| k + 5.0 * s + w).sum();
        let gap = if parts.len() > 1 { ((inner - used) / (parts.len() - 1) as f32).max(4.0 * s) } else { 0.0 };
        let mut x = x0;
        for ((key, what), (kw, ww)) in menu.keys.iter().zip(&parts) {
            let r = Rect::new(x, y, *kw, 17.0 * s, 5.0 * s);
            c.fill(r, Paint::Solid(white(0.10)));
            c.stroke(r, 1.0, white(0.16));
            c.text(x + pad, y + 12.0 * s, key, st(KEY), rgba(t.text, 1.0));
            c.text(x + kw + 5.0 * s, y + 12.5 * s, what, st(SMALL), rgba(t.muted, 1.0));
            x += kw + 5.0 * s + ww + gap;
        }
    }
    c
}

// ---------------------------------------------------------------------------
// The performance card
// ---------------------------------------------------------------------------

const HUD_WIDTH: f32 = 290.0;

fn hud_height(hud: &Hud) -> f32 {
    let mut h = 12.0 + 30.0;
    if !hud.chips.is_empty() {
        h += 26.0;
    }
    if !hud.graph.is_empty() {
        h += 54.0;
    }
    if !hud.stats.is_empty() {
        h += 40.0;
    }
    h += hud.meters.len() as f32 * 26.0;
    h += hud.lines.len() as f32 * 17.0;
    if hud.footer.is_some() {
        h += 22.0;
    }
    h + 12.0
}

/// The F9 card's size before scaling.
pub fn hud_size(hud: &Hud) -> (f32, f32) {
    (HUD_WIDTH, hud_height(hud))
}

pub fn draw_hud(hud: &Hud, scale: f32, theme: &Theme) -> Canvas {
    let s = scale;
    let (width, height) = ((HUD_WIDTH * s).round() as u32, (hud_height(hud) * s).round() as u32);
    let mut c = Canvas::new(width.max(1), height.max(1));
    let t = theme;
    let st = |style: Style| style.scaled(s);
    let white = |a: f32| rgba([255, 255, 255], a);
    let card = Rect::new(0.0, 0.0, width as f32, height as f32, 16.0 * s);
    c.fill(card, Paint::Down(rgba(t.glass, t.glass_alpha), rgba(t.glass, (t.glass_alpha + 0.08).min(1.0))));
    c.stroke(card, 1.0_f32.max(s), white(0.09));
    let x0 = 14.0 * s;
    let right = width as f32 - 14.0 * s;
    let inner = right - x0;
    let mut y = 12.0 * s;

    // The rate, large, then the shown rate and the frame time.
    let base = y + 24.0 * s;
    let big = st(Style::new(26.0, Weight::Bold));
    let mut x = x0;
    match hud.fps {
        Some(fps) => {
            x += c.text(x, base, &format!("{fps:.0}"), big, rgba(t.text, 1.0));
            x += 3.0 * s;
            x += c.text(x, base, "FPS", st(Style::new(10.0, Weight::SemiBold)), rgba(t.muted, 1.0));
            if let Some(shown) = hud.shown_fps {
                x += 6.0 * s;
                c.text(x, base, &format!("({shown:.0})"), st(Style::new(12.0, Weight::SemiBold)), rgba(t.now, 1.0));
            }
        }
        None => {
            c.text(x, base, "–", big, rgba(t.muted, 1.0));
        }
    }
    if let Some(frame) = &hud.frame {
        c.text_right(right, base, frame, st(Style::new(13.0, Weight::Regular)), rgba(t.muted, 1.0));
    }
    y += 30.0 * s;

    if !hud.chips.is_empty() {
        let mut x = x0;
        let style = st(Style::new(10.0, Weight::Bold));
        for (text, colour) in &hud.chips {
            let w = measure(text, style) + 16.0 * s;
            let r = Rect::new(x, y + 2.0 * s, w, 18.0 * s, 9.0 * s);
            c.fill(r, Paint::Solid(rgba(*colour, 0.2)));
            let ink = std::array::from_fn(|n| colour[n].saturating_add(((255 - colour[n]) as f32 * 0.35) as u8));
            c.text(x + 8.0 * s, r.y + 13.0 * s, text, style, rgba(ink, 1.0));
            x += w + 5.0 * s;
            if x > right {
                break;
            }
        }
        y += 26.0 * s;
    }

    if !hud.graph.is_empty() {
        let box_ = Rect::new(x0, y, inner, 50.0 * s, 9.0 * s);
        c.fill(box_, Paint::Solid(white(0.04)));
        c.stroke(box_, 1.0, white(0.08));
        // The top of the graph: at least 33.3 ms (30 fps).
        let top_ms = hud.graph.iter().map(|g| g.0).fold(1000.0 / 30.0, f32::max);
        let (gx0, gx1) = (box_.x + 1.0, box_.x + box_.w - 1.0);
        let (gy0, gy1) = (box_.y + 4.0 * s, box_.y + box_.h - 2.0 * s);
        for frac in [0.5_f32, 0.75] {
            let ly = gy0 + (gy1 - gy0) * frac;
            c.fill(Rect::new(gx0, ly, gx1 - gx0, 1.0, 0.0), Paint::Solid(white(0.07)));
        }
        let n = hud.graph.len();
        let at = |i: usize| gx0 + (gx1 - gx0) * i as f32 / (n.max(2) - 1) as f32;
        let level = |ms: f32| gy1 - (gy1 - gy0) * (ms / top_ms).clamp(0.0, 1.0);
        // The area under the line, column by column, then the line.
        for px in gx0 as i32..gx1 as i32 {
            let f = (px as f32 - gx0) / (gx1 - gx0) * (n.max(2) - 1) as f32;
            let i = (f as usize).min(n - 1);
            let j = (i + 1).min(n - 1);
            let ms = hud.graph[i].0 + (hud.graph[j].0 - hud.graph[i].0) * (f - i as f32);
            let ly = level(ms);
            for py in ly as i32..gy1 as i32 {
                let fade = 1.0 - (py as f32 - ly) / (gy1 - ly).max(1.0);
                c.blend(px, py, rgba(t.accent, 0.28), fade);
            }
        }
        for i in 1..n {
            let (xa, ya, xb, yb) = (at(i - 1), level(hud.graph[i - 1].0), at(i), level(hud.graph[i].0));
            let hitch = hud.graph[i].1;
            let colour = if hitch { rgba(t.later, 1.0) } else { rgba(t.accent, 1.0) };
            draw_line(&mut c, xa, ya, xb, yb, 1.4 * s, colour);
        }
        let small = st(Style::new(9.0, Weight::Regular));
        c.text(gx0 + 5.0 * s, level(top_ms) + 10.0 * s, &format!("{top_ms:.0}"), small, rgba(t.subtle, 1.0));
        y += 54.0 * s;
    }

    if !hud.stats.is_empty() {
        let col = inner / 3.0;
        for (i, (label, value, colour)) in hud.stats.iter().take(3).enumerate() {
            let x = x0 + col * i as f32;
            c.text(x, y + 12.0 * s, &label.to_uppercase(), st(Style { size: 9.0, weight: Weight::SemiBold, tracking: 0.6 }), rgba(t.subtle, 1.0));
            let ink = colour.unwrap_or(t.text);
            // Shrink a long value (down to 10 px) before cutting it.
            let room = col - 6.0 * s;
            let style = [13.0, 12.0, 11.0, 10.0]
                .into_iter()
                .map(|size| st(Style::new(size, Weight::SemiBold)))
                .find(|style| measure(value, *style) <= room)
                .unwrap_or(st(Style::new(10.0, Weight::SemiBold)));
            let v = fit(value, style, room);
            c.text(x, y + 30.0 * s, &v, style, rgba(ink, 1.0));
        }
        y += 40.0 * s;
    }

    for (label, value, full, colour, mark) in &hud.meters {
        c.text(x0, y + 11.0 * s, label, st(SMALL), rgba(t.muted, 1.0));
        c.text_right(right, y + 11.0 * s, value, st(SMALL_BOLD), rgba(t.text, 1.0));
        let track = Rect::new(x0, y + 16.0 * s, inner, 4.0 * s, 2.0 * s);
        c.fill(track, Paint::Solid(white(0.08)));
        c.fill(Rect::new(x0, track.y, inner * full.clamp(0.0, 1.0), track.h, track.r), Paint::Solid(rgba(*colour, 1.0)));
        if let Some(mark) = mark {
            let mx = x0 + inner * mark.clamp(0.0, 1.0);
            c.fill(Rect::new(mx - 0.75 * s, track.y - 3.0 * s, 1.5 * s, track.h + 6.0 * s, 0.0), Paint::Solid(white(0.8)));
        }
        y += 26.0 * s;
    }

    for (label, value, colour) in &hud.lines {
        c.text(x0, y + 12.0 * s, label, st(SMALL), rgba(t.muted, 1.0));
        c.text_right(right, y + 12.0 * s, value, st(SMALL_BOLD), rgba(colour.unwrap_or(t.text), 1.0));
        y += 17.0 * s;
    }

    if let Some((text, dot)) = &hud.footer {
        c.fill(Rect::new(x0, y + 8.0 * s, 6.0 * s, 6.0 * s, 3.0 * s), Paint::Solid(rgba(*dot, 1.0)));
        let text = fit(text, st(SMALL), inner - 12.0 * s);
        c.text(x0 + 12.0 * s, y + 15.0 * s, &text, st(SMALL), rgba(t.muted, 1.0));
    }
    c
}

/// A line with round ends, `width` thick.
fn draw_line(c: &mut Canvas, xa: f32, ya: f32, xb: f32, yb: f32, width: f32, colour: Rgba) {
    let (x0, x1) = ((xa.min(xb) - width).floor() as i32, (xa.max(xb) + width).ceil() as i32);
    let (y0, y1) = ((ya.min(yb) - width).floor() as i32, (ya.max(yb) + width).ceil() as i32);
    let (dx, dy) = (xb - xa, yb - ya);
    let len2 = (dx * dx + dy * dy).max(1e-6);
    for py in y0..y1 {
        for px in x0..x1 {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let t = (((fx - xa) * dx + (fy - ya) * dy) / len2).clamp(0.0, 1.0);
            let d = (fx - (xa + dx * t)).hypot(fy - (ya + dy * t)) - width / 2.0;
            c.blend(px, py, colour, coverage(d));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(label: &str, value: Value, selected: bool) -> Item {
        Item { label: label.into(), tag: Some(Tag { text: "Azonnal".into(), kind: TagKind::Now }), value, selected, editing: false }
    }

    fn menu() -> Menu {
        Menu {
            eyebrow: "Overdose beállítások".into(),
            title: "Grafika".into(),
            subtitle: "2560 × 1440 · DLSS Minőség".into(),
            stat: "51 FPS · 19,6 ms".into(),
            mode: Some((["Egyszerű".into(), "Haladó".into()], 0)),
            limiter: None,
            tabs: vec!["Gyors".into(), "Kijelző".into()],
            tab: 0,
            items: vec![
                item("Felskálázó", Value::Choice("DLSS".into()), false),
                item("Képkocka-korlát", Value::Choice("60 FPS".into()), true),
                item("Élesítés", Value::Slider { at: 0.2, mark: None, text: "0,20".into() }, false),
                item("Mozgási elmosódás", Value::Switch(false), false),
            ],
            first: 0,
            total: 4,
            about_title: "Képkocka-korlát".into(),
            about: "Legfeljebb ennyi képkockát rajzol a játék másodpercenként.".into(),
            notes: vec![],
            buttons: vec!["Összes beállítás".into()],
            keys: vec![("Enter".into(), "Módosítás".into())],
        }
    }

    #[test]
    fn every_letter_of_the_launchers_languages_has_a_glyph() {
        for c in "áéíóöőúüűÁÉÍÓÖŐÚÜŰąćęłńśźżäßçñàèìòùâêîôûãõ·×…–—←→".chars() {
            assert_ne!(font(Weight::Regular).lookup_glyph_index(c), 0, "{c}");
        }
    }

    #[test]
    fn the_menu_lays_out_its_rows_and_slider_and_draws_at_its_size() {
        let m = menu();
        let lay = layout(&m);
        assert_eq!(lay.rows.len(), 4);
        assert_eq!(lay.tracks.len(), 1);
        assert_eq!(lay.tracks[0].0, 2);
        assert!(lay.tracks[0].1 < lay.tracks[0].2);
        for scale in [1.0, 1.5, 2.0] {
            let c = draw_menu(&m, scale, &THEME);
            assert_eq!(c.width, (lay.width * scale).round() as u32);
            assert_eq!(c.height, (lay.height * scale).round() as u32);
            // The corners stay clear, the middle is covered.
            let px = c.premultiplied();
            assert_eq!(px[0][3], 0);
            assert!(px[(c.height / 2 * c.width + c.width / 2) as usize][3] > 150);
        }
    }

    #[test]
    fn text_that_does_not_fit_is_cut_with_an_ellipsis() {
        let style = Style::new(12.0, Weight::Regular);
        let long = "Neural Rendering resolution and more words";
        let cut = fit(long, style, 80.0);
        assert!(cut.ends_with('…'));
        assert!(measure(&cut, style) <= 80.0);
        assert_eq!(fit("DLSS", style, 80.0), "DLSS");
        assert_eq!(wrap("a b c", style, 1000.0), vec!["a b c"]);
        assert!(wrap(long, style, 60.0).len() > 2);
    }

    #[test]
    fn the_hud_draws_with_and_without_figures() {
        let hud = Hud {
            fps: None,
            shown_fps: None,
            frame: None,
            chips: vec![],
            graph: vec![],
            stats: vec![],
            meters: vec![],
            lines: vec![],
            footer: None,
        };
        let c = draw_hud(&hud, 1.0, &THEME);
        assert_eq!((c.width, c.height), (HUD_WIDTH as u32, hud_height(&hud) as u32));
        let full = Hud {
            fps: Some(51.0),
            shown_fps: Some(102.0),
            frame: Some("19,6 ms".into()),
            chips: vec![("DLSS".into(), THEME.accent)],
            graph: (0..120).map(|i| (19.0 + (i % 7) as f32, i == 50)).collect(),
            stats: vec![("GPU".into(), "93%".into(), Some(GPU))],
            meters: vec![("VRAM".into(), "6,2 / 8,0 GB".into(), 0.77, VRAM, Some(0.9))],
            lines: vec![("RAM".into(), "12,4 GB".into(), None)],
            footer: Some(("Reflex".into(), THEME.now)),
        };
        let c = draw_hud(&full, 1.25, &THEME);
        assert!(c.height > (hud_height(&hud) * 1.25) as u32);
    }
}
