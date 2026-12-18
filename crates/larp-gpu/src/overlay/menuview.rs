//! The redesigned settings menu (6City edition): drawn on the processor
//! into a [`Picture`] like a text panel, but laid out freely: real fonts
//! (Barlow, SIL OFL, in `assets/`), tabs for the categories, a slider or a
//! row of buttons for each option, and a side panel that explains the option
//! the cursor is on and lists its choices.
//!
//! `larp_hle::settings` builds a [`MenuView`] and [`show`]s it; the copy
//! into the back buffer is the panels' own (`super::copy`), so the picture
//! is opaque and sits in the middle of the output. [`hit`] answers what is
//! under a point of the output, from the layout of the last drawing.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

use super::{Picture, Place};

pub(super) mod card;

#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub text: String,
    /// How many of its options are not at their default.
    pub changed: u32,
}

/// What a row's control is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowKind {
    /// A slider, or a button for each of up to three choices.
    #[default]
    Choices,
    /// A key bound to an action: its value in a key cap, lit while the
    /// menu listens for the new key.
    Key { listening: bool },
    /// One button, its value the text on it.
    Button,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub kind: RowKind,
    pub label: String,
    /// The value as shown at the row's right.
    pub value: String,
    /// Every choice's text, the default first.
    pub choices: Vec<String>,
    /// The choice shown (the one being chosen, while one is).
    pub at: usize,
    pub changed: bool,
    /// Fixed elsewhere (by the environment): shown, not changed here.
    pub fixed: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Info {
    pub label: String,
    pub value: String,
    pub about: String,
    pub options_title: String,
    /// Each choice's text and whether it is the current one.
    pub options: Vec<(String, bool)>,
    /// Name, value, and whether the value is a warning.
    pub facts: Vec<(String, String, bool)>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuView {
    pub fr: bool,
    pub compact: bool,
    /// See-through: the frame shows faintly through the menu's ground.
    pub glass: bool,
    pub subtitle: String,
    pub tabs: Vec<Tab>,
    pub tab: usize,
    pub heading: String,
    pub heading_note: String,
    pub rows: Vec<RowView>,
    pub selected: usize,
    pub info: Info,
    pub file_note: String,
    /// A key cap and what it does.
    pub hints: Vec<(String, String)>,
}

/// What is under a point of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Tab(usize),
    Row(usize),
    /// A row and one of its choices (a place on its slider, or a button).
    Choice(usize, usize),
    Language,
    Size,
    Glass,
}

static VIEW: Mutex<Option<(u64, MenuView)>> = Mutex::new(None);

/// A part of the drawing that answers for itself, or a slider that answers
/// for the choice nearest the point (the row, and how many choices).
#[derive(Debug, Clone, Copy)]
enum Zone {
    Is(Hit),
    Slider(usize, usize),
}

struct Layout {
    out: (u32, u32),
    origin: (i32, i32),
    hits: Vec<(Zone, [f32; 4])>,
}

static LAYOUT: Mutex<Option<Layout>> = Mutex::new(None);

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shows the menu in the middle from the next present on, in place of the
/// panel or the menu shown there.
pub fn show(view: MenuView) {
    let number = super::NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
    *held(&VIEW) = Some((number, view));
    super::mark_shown(Place::Middle);
}

/// A text panel takes the middle: the menu is no longer the one drawn there.
pub(super) fn clear() {
    *held(&VIEW) = None;
    *held(&LAYOUT) = None;
}

/// The menu to draw in the middle, if one shows: its number, and the view
/// unless it is the one numbered `drawn`.
pub(super) fn pending(drawn: u64) -> Option<(u64, Option<MenuView>)> {
    let view = held(&VIEW);
    let (number, view) = view.as_ref()?;
    Some((*number, (*number != drawn).then(|| view.clone())))
}

/// How many rows a page of the list holds.
pub fn visible(compact: bool) -> usize {
    if compact { 6 } else { 10 }
}

/// What is under the point (`nx`, `ny`) of the output (each from 0 to 1),
/// by the last drawing.
pub fn hit(nx: f32, ny: f32) -> Option<Hit> {
    let layout = held(&LAYOUT);
    let l = layout.as_ref()?;
    let x = nx * l.out.0 as f32 - l.origin.0 as f32;
    let y = ny * l.out.1 as f32 - l.origin.1 as f32;
    // The last laid wins: a slider lies over its row.
    l.hits.iter().rev().find(|(_, r)| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]).map(|(zone, r)| match *zone {
        Zone::Slider(row, n) => {
            let t = ((x - r[0]) / (r[2] - r[0]).max(1.0)).clamp(0.0, 1.0);
            Hit::Choice(row, (t * n.saturating_sub(1) as f32).round() as usize)
        }
        Zone::Is(hit) => hit,
    })
}

type Rgb = [u8; 3];

const BG: Rgb = [17, 17, 20];
const INSET: Rgb = [8, 8, 10];
const BORDER: Rgb = [46, 46, 54];
const BORDER_STRONG: Rgb = [75, 75, 87];
const FG: Rgb = [244, 242, 247];
const SOFT: Rgb = [226, 224, 232];
const MUTED: Rgb = [174, 171, 184];
const PINK: Rgb = [255, 79, 154];
const ORANGE: Rgb = [255, 160, 74];
const VIOLET: Rgb = [138, 92, 255];
const INK: Rgb = [20, 16, 22];
const WHITE: Rgb = [255, 255, 255];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t + 0.5) as u8)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Face {
    Body,
    Semi,
    Cond,
    Logo,
}

fn font(face: Face) -> &'static fontdue::Font {
    static FONTS: OnceLock<[fontdue::Font; 4]> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let load = |bytes: &[u8]| {
            fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).expect("a font of ours")
        };
        [
            load(include_bytes!("assets/Barlow-Medium.ttf")),
            load(include_bytes!("assets/Barlow-SemiBold.ttf")),
            load(include_bytes!("assets/BarlowCondensed-Bold.ttf")),
            load(include_bytes!("assets/Barlow-BlackItalic.ttf")),
        ]
    });
    &fonts[face as usize]
}

struct Glyph {
    left: i32,
    /// From the baseline up to the bitmap's top row.
    top: i32,
    width: i32,
    height: i32,
    advance: f32,
    cover: Vec<u8>,
}

fn glyph(face: Face, c: char, px: f32) -> Arc<Glyph> {
    static GLYPHS: Mutex<Option<HashMap<(Face, char, u32), Arc<Glyph>>>> = Mutex::new(None);
    let key = (face, c, (px * 4.0).round().max(4.0) as u32);
    let mut glyphs = held(&GLYPHS);
    let glyphs = glyphs.get_or_insert_with(HashMap::new);
    if let Some(g) = glyphs.get(&key) {
        return g.clone();
    }
    let (m, cover) = font(face).rasterize(c, key.2 as f32 / 4.0);
    let g = Arc::new(Glyph {
        left: m.xmin,
        top: m.ymin + m.height as i32,
        width: m.width as i32,
        height: m.height as i32,
        advance: m.advance_width,
        cover,
    });
    glyphs.insert(key, g.clone());
    g
}

fn text_width(face: Face, px: f32, text: &str, spacing: f32) -> f32 {
    text.chars().map(|c| glyph(face, c, px).advance + spacing).sum()
}

/// `text` in lines no wider than `width`.
fn wrap(face: Face, px: f32, text: &str, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if line.is_empty() {
            line.push_str(word);
        } else if text_width(face, px, &format!("{line} {word}"), 0.0) > width {
            lines.push(word.to_owned());
        } else {
            line.push(' ');
            line.push_str(word);
        }
    }
    lines
}

/// `text`, cut with an ellipsis if wider than `width`.
fn fit(face: Face, px: f32, text: &str, width: f32) -> String {
    if text_width(face, px, text, 0.0) <= width {
        return text.to_owned();
    }
    let mut cut: String = text.to_owned();
    while cut.pop().is_some() {
        let with = format!("{}…", cut.trim_end());
        if text_width(face, px, &with, 0.0) <= width {
            return with;
        }
    }
    String::new()
}

struct Canvas {
    w: i32,
    h: i32,
    px: Vec<Rgb>,
    /// How much of each pixel the menu covers (255: wholly), kept in the
    /// see-through mode: the ground starts faint and what is drawn over it
    /// covers more.
    cover: Option<Vec<u8>>,
}

impl Canvas {
    #[inline]
    fn put(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let at = (y * self.w + x) as usize;
        let p = &mut self.px[at];
        if a >= 1.0 {
            *p = c;
        } else {
            *p = mix(*p, c, a);
        }
        if let Some(cover) = self.cover.as_mut() {
            let was = f32::from(cover[at]);
            cover[at] = (was + (255.0 - was) * a.min(1.0) + 0.5) as u8;
        }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: f32) {
        let (x0, x1) = ((x.round() as i32).max(0), ((x + w).round() as i32).min(self.w));
        let (y0, y1) = ((y.round() as i32).max(0), ((y + h).round() as i32).min(self.h));
        for py in y0..y1 {
            for px in x0..x1 {
                self.put(px, py, c, a);
            }
        }
    }

    /// A rounded rectangle; `colour` is given how far across it a pixel is
    /// (0 to 1). `line` above 0 draws only a frame that thick.
    #[allow(clippy::too_many_arguments)]
    fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, line: f32, a: f32, colour: impl Fn(f32) -> Rgb) {
        let (hx, hy) = (w / 2.0, h / 2.0);
        let (cx, cy) = (x + hx, y + hy);
        let r = r.min(hx).min(hy);
        for py in y.floor() as i32..(y + h).ceil() as i32 {
            for px in x.floor() as i32..(x + w).ceil() as i32 {
                let qx = (px as f32 + 0.5 - cx).abs() - (hx - r);
                let qy = (py as f32 + 0.5 - cy).abs() - (hy - r);
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                let mut cover = (0.5 - d).clamp(0.0, 1.0);
                if line > 0.0 {
                    cover -= (0.5 - (d + line)).clamp(0.0, 1.0);
                }
                if cover > 0.0 {
                    self.put(px, py, colour((px as f32 + 0.5 - x) / w), a * cover);
                }
            }
        }
    }

    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: f32) {
        self.round(x, y, w, h, r, 0.0, a, |_| c);
    }

    fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, line: f32, c: Rgb) {
        self.round(x, y, w, h, r, line, 1.0, |_| c);
    }

    /// Text from `x` on the baseline `y`; returns its width.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, face: Face, px: f32, x: f32, y: f32, text: &str, c: Rgb, spacing: f32) -> f32 {
        let mut pen = x;
        for ch in text.chars() {
            let g = glyph(face, ch, px);
            let (gx, gy) = ((pen + g.left as f32).round() as i32, (y - g.top as f32).round() as i32);
            for j in 0..g.height {
                for i in 0..g.width {
                    let v = g.cover[(j * g.width + i) as usize];
                    if v != 0 {
                        self.put(gx + i, gy + j, c, f32::from(v) / 255.0);
                    }
                }
            }
            pen += g.advance + spacing;
        }
        pen - x
    }

    /// Text whose right end is at `x`.
    fn text_right(&mut self, face: Face, px: f32, x: f32, y: f32, text: &str, c: Rgb) {
        let w = text_width(face, px, text, 0.0);
        self.text(face, px, x - w, y, text, c, 0.0);
    }

    /// Text centred on `x`.
    fn text_mid(&mut self, face: Face, px: f32, x: f32, y: f32, text: &str, c: Rgb) {
        let w = text_width(face, px, text, 0.0);
        self.text(face, px, x - w / 2.0, y, text, c, 0.0);
    }

    fn mask(&mut self, m: &Mask, x: i32, y: i32, c: Rgb, strength: f32) {
        for j in 0..m.h {
            for i in 0..m.w {
                let a = m.a[(j * m.w + i) as usize] * strength;
                if a > 0.004 {
                    self.put(x + i, y + j, c, a.min(1.0));
                }
            }
        }
    }
}

/// Coverage of its own, to blur into a glow.
struct Mask {
    w: i32,
    h: i32,
    a: Vec<f32>,
}

impl Mask {
    fn new(w: i32, h: i32) -> Mask {
        Mask { w, h, a: vec![0.0; (w.max(1) * h.max(1)) as usize] }
    }

    fn set(&mut self, x: i32, y: i32, a: f32) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            let p = &mut self.a[(y * self.w + x) as usize];
            *p = p.max(a);
        }
    }

    fn text(&mut self, face: Face, px: f32, x: f32, y: f32, text: &str) -> f32 {
        let mut pen = x;
        for ch in text.chars() {
            let g = glyph(face, ch, px);
            let (gx, gy) = ((pen + g.left as f32).round() as i32, (y - g.top as f32).round() as i32);
            for j in 0..g.height {
                for i in 0..g.width {
                    self.set(gx + i, gy + j, f32::from(g.cover[(j * g.width + i) as usize]) / 255.0);
                }
            }
            pen += g.advance;
        }
        pen - x
    }

    /// A line from `a` to `b`, `thick` wide.
    fn line(&mut self, a: (f32, f32), b: (f32, f32), thick: f32) {
        let half = thick / 2.0;
        let (x0, x1) = ((a.0.min(b.0) - half - 1.0).floor() as i32, (a.0.max(b.0) + half + 1.0).ceil() as i32);
        let (y0, y1) = ((a.1.min(b.1) - half - 1.0).floor() as i32, (a.1.max(b.1) + half + 1.0).ceil() as i32);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let t = ((px * dx + py * dy) / len2).clamp(0.0, 1.0);
                let d = (px - t * dx).hypot(py - t * dy);
                self.set(x, y, (half + 0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    /// Blurred by three box passes of `r` pixels each way.
    fn blurred(&self, r: i32) -> Mask {
        let r = r.max(1);
        let mut from = self.a.clone();
        let mut to = vec![0.0f32; from.len()];
        let n = (2 * r + 1) as f32;
        for _ in 0..3 {
            for y in 0..self.h {
                let row = (y * self.w) as usize;
                let mut sum = 0.0;
                for x in -r..=r {
                    sum += if x >= 0 && x < self.w { from[row + x as usize] } else { 0.0 };
                }
                for x in 0..self.w {
                    to[row + x as usize] = sum / n;
                    let (out, inn) = (x - r, x + r + 1);
                    sum += if inn < self.w { from[row + inn as usize] } else { 0.0 };
                    sum -= if out >= 0 { from[row + out as usize] } else { 0.0 };
                }
            }
            for x in 0..self.w {
                let mut sum = 0.0;
                for y in -r..=r {
                    sum += if y >= 0 && y < self.h { to[(y * self.w + x) as usize] } else { 0.0 };
                }
                for y in 0..self.h {
                    from[(y * self.w + x) as usize] = sum / n;
                    let (out, inn) = (y - r, y + r + 1);
                    sum += if inn < self.h { to[(inn * self.w + x) as usize] } else { 0.0 };
                    sum -= if out >= 0 { to[(out * self.w + x) as usize] } else { 0.0 };
                }
            }
        }
        Mask { w: self.w, h: self.h, a: from }
    }
}

/// White letters with a white glow close by and a pink one further out;
/// `draw` lays them into a mask `pad` pixels in from its corner. Returns
/// nothing: the mask is laid at (`x` - pad, `y` - pad).
fn glow(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, k: f32, draw: impl FnOnce(&mut Mask, f32)) {
    let pad = (16.0 * k).ceil();
    let mut m = Mask::new((w + 2.0 * pad).ceil() as i32, (h + 2.0 * pad).ceil() as i32);
    draw(&mut m, pad);
    let (ox, oy) = ((x - pad).round() as i32, (y - pad).round() as i32);
    c.mask(&m.blurred((5.0 * k).round() as i32), ox, oy, PINK, 1.5);
    c.mask(&m.blurred((2.0 * k).round() as i32), ox, oy, [255, 170, 220], 1.1);
    c.mask(&m, ox, oy, WHITE, 1.0);
}

static PALMS: &[u8] = include_bytes!("assets/palms_380x430.a8");
const PALMS_W: usize = 380;
const PALMS_H: usize = 430;

/// The sunset halo and the palms' silhouettes in the panel's bottom right corner.
fn palms(c: &mut Canvas, k: f32) {
    let (w, h) = (c.w as f32, c.h as f32);
    let (cx, cy, r) = (w - 140.0 * k, h - 110.0 * k, 180.0 * k);
    for y in (cy - r).floor() as i32..c.h {
        for x in (cx - r).floor() as i32..c.w {
            let t = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) / r;
            if t < 0.7 {
                let a = if t < 0.45 { 0.26 - (0.14 * t / 0.45) } else { 0.12 * (0.7 - t) / 0.25 };
                c.put(x, y, mix([255, 110, 130], ORANGE, t / 0.7), a);
            }
        }
    }
    let (ox, oy) = (w - PALMS_W as f32 * k, h - PALMS_H as f32 * k);
    for y in oy.floor().max(0.0) as i32..c.h {
        for x in ox.floor().max(0.0) as i32..c.w {
            let (u, v) = ((x as f32 + 0.5 - ox) / k - 0.5, (y as f32 + 0.5 - oy) / k - 0.5);
            let (u0, v0) = (u.floor(), v.floor());
            let at = |i: f32, j: f32| {
                if i < 0.0 || j < 0.0 || i >= PALMS_W as f32 || j >= PALMS_H as f32 {
                    0.0
                } else {
                    f32::from(PALMS[j as usize * PALMS_W + i as usize])
                }
            };
            let (fu, fv) = (u - u0, v - v0);
            let a = (at(u0, v0) * (1.0 - fu) + at(u0 + 1.0, v0) * fu) * (1.0 - fv)
                + (at(u0, v0 + 1.0) * (1.0 - fu) + at(u0 + 1.0, v0 + 1.0) * fu) * fv;
            if a > 1.0 {
                c.put(x, y, [0, 0, 0], a / 255.0);
            }
        }
    }
}

/// A key cap: the arrows are drawn, the rest is text. Returns its width.
fn key_cap(c: &mut Canvas, k: f32, x: f32, mid: f32, cap: &str) -> f32 {
    let px = 13.0 * k;
    let arrows: Vec<char> = cap.chars().filter(|ch| "↑↓←→".contains(*ch)).collect();
    let inner = if arrows.is_empty() { text_width(Face::Semi, px, cap, 0.0) } else { arrows.len() as f32 * 14.0 * k };
    let w = (inner + 14.0 * k).max(28.0 * k);
    c.frame(x, mid - 12.0 * k, w, 24.0 * k, 6.0 * k, (1.0 * k).max(1.0), BORDER_STRONG);
    if arrows.is_empty() {
        c.text_mid(Face::Semi, px, x + w / 2.0, mid + px * 0.34, cap, FG);
    } else {
        let mut ax = x + (w - inner) / 2.0;
        for a in arrows {
            // An arrow: a shaft and the two strokes of its head.
            let (mw, mh) = ((14.0 * k).ceil(), (24.0 * k).ceil());
            let mut m = Mask::new(mw as i32, mh as i32);
            let (cx, cy, l, hd, t) = (mw / 2.0, mh / 2.0, 5.0 * k, 3.5 * k, (1.6 * k).max(1.2));
            let (dx, dy) = match a {
                '↑' => (0.0, -1.0),
                '↓' => (0.0, 1.0),
                '←' => (-1.0, 0.0),
                _ => (1.0, 0.0),
            };
            let tip = (cx + dx * l, cy + dy * l);
            m.line((cx - dx * l, cy - dy * l), tip, t);
            m.line(tip, (tip.0 - dx * hd - dy * hd, tip.1 - dy * hd - dx * hd), t);
            m.line(tip, (tip.0 - dx * hd + dy * hd, tip.1 - dy * hd + dx * hd), t);
            c.mask(&m, ax.round() as i32, (mid - mh / 2.0).round() as i32, FG, 1.0);
            ax += 14.0 * k;
        }
    }
    w
}

/// How much the menu's ground covers the frame in the see-through mode.
const GLASS_GROUND: u8 = 185;

/// Draws the menu for an output of `out_w` x `out_h` and keeps its layout.
/// In the see-through mode the second value is how much of each pixel the
/// menu covers (its corners rounded off).
pub(super) fn raster(view: &MenuView, out_w: u32, out_h: u32) -> (Picture, Option<Vec<u8>>) {
    let k = (out_w as f32 / 1280.0).min(out_h as f32 / 800.0).max(0.5);
    let (dw, dh) = if view.compact { (780.0, 560.0) } else { (1180.0, 740.0) };
    let (w, h) = (((dw * k).round() as u32).min(out_w).max(1), ((dh * k).round() as u32).min(out_h).max(1));
    let mut c = Canvas {
        w: w as i32,
        h: h as i32,
        px: vec![BG; (w * h) as usize],
        cover: view.glass.then(|| vec![GLASS_GROUND; (w * h) as usize]),
    };
    let (wf, hf) = (w as f32, h as f32);
    let u = |v: f32| v * k;
    let one = u(1.0).round().max(1.0);
    let mut hits: Vec<(Zone, [f32; 4])> = Vec::new();

    palms(&mut c, k);

    // The accent strip.
    for x in 0..c.w {
        let t = x as f32 / wf;
        let colour = if t < 0.5 { mix(PINK, ORANGE, t * 2.0) } else { mix(ORANGE, VIOLET, t * 2.0 - 1.0) };
        for y in 0..u(3.0).round().max(1.0) as i32 {
            c.put(x, y, colour, 1.0);
        }
    }

    // The header.
    let top = u(3.0);
    let head_h = u(76.0);
    let mid = top + head_h / 2.0;
    c.rect(0.0, top + head_h - one, wf, one, BORDER, 1.0);
    let mut x = u(28.0);
    // Compact or large.
    let b = u(44.0);
    c.frame(x, mid - b / 2.0, b, b, u(10.0), one, BORDER_STRONG);
    {
        // Two corners of a square: outwards to enlarge, inwards to shrink.
        let (cx, cy, a, l) = (x + b / 2.0, mid, u(8.0), u(5.0));
        let mut m = Mask::new(c.w, (top + head_h) as i32);
        let t = u(2.0);
        let s = if view.compact { 1.0 } else { -1.0 };
        for (sx, sy) in [(1.0f32, -1.0f32), (-1.0, 1.0)] {
            let (px, py) = if view.compact { (cx + sx * a, cy + sy * a) } else { (cx + sx * u(3.0), cy + sy * u(3.0)) };
            m.line((px, py), (px - s * sx * l, py), t);
            m.line((px, py), (px, py - s * sy * l), t);
            m.line((cx + sx * u(2.0), cy + sy * u(2.0)), (cx + sx * a, cy + sy * a), t);
        }
        c.mask(&m, 0, 0, ORANGE, 1.0);
    }
    hits.push((Zone::Is(Hit::Size), [x, mid - b / 2.0, x + b, mid + b / 2.0]));
    x += b + u(18.0);
    // VODKA.
    let logo_px = u(40.0);
    let logo_w = text_width(Face::Logo, logo_px, "VODKA", 0.0);
    glow(&mut c, x, mid - logo_px * 0.5, logo_w, logo_px, k, |m, pad| {
        m.text(Face::Logo, logo_px, pad, pad + logo_px * 0.86, "VODKA");
    });
    x += logo_w + u(14.0);
    c.rect(x, mid - u(20.0), u(2.0).max(1.0), u(40.0), BORDER_STRONG, 1.0);
    x += u(16.0);
    // 6City, its star over the 6 as on its logo.
    c.text(Face::Semi, u(11.0), x, mid - u(9.0), "EDITION", [201, 198, 209], u(3.0));
    let who_px = u(26.0);
    let six_w = text_width(Face::Logo, who_px, "6", 0.0);
    let room = u(8.0);
    let who_w = six_w + room + text_width(Face::Logo, who_px, "CITY", 0.0);
    let star = u(14.0);
    glow(&mut c, x, mid - u(4.0), who_w + star / 2.0, who_px, k, |m, pad| {
        m.text(Face::Logo, who_px, pad, pad + who_px * 0.86, "6");
        m.text(Face::Logo, who_px, pad + six_w + room, pad + who_px * 0.86, "CITY");
        let (cx, cy, r) = (pad + six_w + room * 0.45, pad + u(1.0), star / 2.0);
        let point = |i: usize| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let r = if i % 2 == 0 { r } else { r * 0.42 };
            (cx + r * a.cos(), cy + r * a.sin())
        };
        for i in 0..10 {
            m.line(point(i), point((i + 1) % 10), u(2.0));
            m.line((cx, cy), point(i), u(2.0));
        }
    });
    x += who_w.max(text_width(Face::Semi, u(11.0), "EDITION", u(3.0))) + star / 2.0 + u(22.0);
    if !view.compact {
        c.text(Face::Cond, u(20.0), x, mid + u(7.0), &view.subtitle.to_uppercase(), [201, 198, 209], u(3.0));
    }
    // FR / EN.
    {
        let px = u(18.0);
        let (track_w, track_h) = (u(58.0), u(32.0));
        let en_w = text_width(Face::Cond, px, "EN", u(1.0));
        let fr_w = text_width(Face::Cond, px, "FR", u(1.0));
        let right = wf - u(28.0);
        let track_x = right - en_w - u(10.0) - track_w;
        let left = track_x - u(10.0) - fr_w;
        let off: Rgb = [139, 137, 150];
        c.text(Face::Cond, px, left, mid + px * 0.34, "FR", if view.fr { WHITE } else { off }, u(1.0));
        c.fill(track_x, mid - track_h / 2.0, track_w, track_h, track_h / 2.0, PINK, 1.0);
        let knob = u(13.0);
        let kx = if view.fr { track_x + u(3.0) + knob } else { track_x + track_w - u(3.0) - knob };
        c.fill(kx - knob, mid - knob, 2.0 * knob, 2.0 * knob, knob, WHITE, 1.0);
        c.text(Face::Cond, px, right - en_w, mid + px * 0.34, "EN", if view.fr { off } else { WHITE }, u(1.0));
        hits.push((Zone::Is(Hit::Language), [left - u(6.0), mid - u(22.0), right + u(6.0), mid + u(22.0)]));
        // See-through, left of it.
        let label = if view.fr { "TRANSPARENT" } else { "SEE-THROUGH" };
        let label_px = u(if view.compact { 14.0 } else { 16.0 });
        let label_w = text_width(Face::Cond, label_px, label, u(1.0));
        let track_x = left - u(26.0) - track_w;
        let label_x = track_x - u(10.0) - label_w;
        c.text(Face::Cond, label_px, label_x, mid + label_px * 0.34, label, if view.glass { WHITE } else { off }, u(1.0));
        c.fill(track_x, mid - track_h / 2.0, track_w, track_h, track_h / 2.0, if view.glass { PINK } else { [68, 68, 79] }, 1.0);
        let kx = if view.glass { track_x + track_w - u(3.0) - knob } else { track_x + u(3.0) + knob };
        c.fill(kx - knob, mid - knob, 2.0 * knob, 2.0 * knob, knob, WHITE, 1.0);
        hits.push((Zone::Is(Hit::Glass), [label_x - u(6.0), mid - u(22.0), track_x + track_w + u(6.0), mid + u(22.0)]));
    }

    // The footer.
    let foot_h = u(60.0);
    let foot_y = hf - foot_h;
    c.rect(0.0, foot_y, wf, foot_h, [10, 10, 12], 0.6);
    c.rect(0.0, foot_y, wf, one, BORDER, 1.0);
    {
        let mut hx = u(28.0);
        let fm = foot_y + foot_h / 2.0;
        for (cap, what) in &view.hints {
            let need = text_width(Face::Body, u(14.0), what, 0.0) + u(60.0);
            if hx + need > wf - u(20.0) {
                break;
            }
            hx += key_cap(&mut c, k, hx, fm, cap) + u(8.0);
            hx += c.text(Face::Body, u(14.0), hx, fm + u(5.0), what, [201, 198, 209], 0.0) + u(20.0);
        }
    }

    // The body.
    let body_y = top + head_h + u(20.0);
    let body_b = foot_y - u(20.0);
    // The tabs.
    let side_x = u(24.0);
    let side_w = u(if view.compact { 160.0 } else { 200.0 });
    let tab_h = u(46.0);
    for (i, tab) in view.tabs.iter().enumerate() {
        let y = body_y + i as f32 * (tab_h + u(6.0));
        let on = i == view.tab;
        if on {
            c.round(side_x, y, side_w, tab_h, u(10.0), 0.0, 1.0, |t| mix(PINK, [255, 143, 90], t));
        }
        let colour = if on { INK } else { FG };
        c.text(Face::Cond, u(19.0), side_x + u(14.0), y + tab_h / 2.0 + u(6.5), &tab.text.to_uppercase(), colour, u(1.0));
        if tab.changed > 0 {
            let colour = if on { INK } else { ORANGE };
            c.text_right(Face::Semi, u(13.0), side_x + side_w - u(14.0), y + tab_h / 2.0 + u(4.5), &tab.changed.to_string(), colour);
        }
        hits.push((Zone::Is(Hit::Tab(i)), [side_x, y, side_x + side_w, y + tab_h]));
    }
    if !view.compact && !view.file_note.is_empty() {
        let lines = wrap(Face::Body, u(13.0), &view.file_note, side_w - u(28.0));
        let box_h = lines.len() as f32 * u(18.0) + u(22.0);
        let y = body_b - box_h;
        if y > body_y + view.tabs.len() as f32 * (tab_h + u(6.0)) {
            c.frame(side_x, y, side_w, box_h, u(10.0), one, BORDER);
            for (i, line) in lines.iter().enumerate() {
                c.text(Face::Body, u(13.0), side_x + u(14.0), y + u(25.0) + i as f32 * u(18.0), line, MUTED, 0.0);
            }
        }
    }

    // The list.
    let info_w = if view.compact { 0.0 } else { u(280.0) };
    let list_x = side_x + side_w + u(24.0);
    let list_r = wf - u(24.0) - if view.compact { 0.0 } else { info_w + u(24.0) };
    let list_w = list_r - list_x;
    c.text(Face::Cond, u(26.0), list_x + u(18.0), body_y + u(30.0), &view.heading.to_uppercase(), FG, u(1.0));
    c.text_right(Face::Body, u(13.0), list_r - u(18.0), body_y + u(27.0), &view.heading_note, MUTED);
    let rows_y = body_y + u(44.0);
    let row_h = u(50.0);
    let shown = visible(view.compact);
    let first = if view.rows.is_empty() { 0 } else { view.selected.min(view.rows.len() - 1) / shown * shown };
    // Compact: less for the control and the value, so the labels keep their room.
    let value_w = u(if view.compact { 96.0 } else { 110.0 });
    let control_w = if view.compact { list_w * 0.40 } else { (list_w * 0.42).min(u(300.0)) };
    let control_x = list_r - u(18.0) - value_w - u(16.0) - control_w;
    for (slot, row) in view.rows.iter().enumerate().skip(first).take(shown) {
        let y = rows_y + (slot - first) as f32 * row_h;
        let selected = slot == view.selected;
        if selected {
            c.fill(list_x, y + u(2.0), list_w, row_h - u(4.0), u(10.0), PINK, 0.14);
        }
        hits.push((Zone::Is(Hit::Row(slot)), [list_x, y, list_r, y + row_h]));
        let rm = y + row_h / 2.0;
        let label_w = control_x - u(16.0) - (list_x + u(18.0));
        let label = fit(Face::Body, u(16.0), &row.label, label_w);
        c.text(Face::Body, u(16.0), list_x + u(18.0), rm + u(5.5), &label, if selected { WHITE } else { SOFT }, 0.0);
        let n = row.choices.len().max(1);
        let at = row.at.min(n - 1);
        let live = if row.fixed { MUTED } else { PINK };
        if row.kind != RowKind::Choices {
            // A key cap or a button across the control's place, and no value beside it.
            let (by, bh) = (rm - u(17.0), u(34.0));
            let wide = control_w + u(16.0) + value_w;
            let text = fit(Face::Semi, u(14.0), &row.value, wide - u(16.0));
            match row.kind {
                RowKind::Key { listening: true } => {
                    c.fill(control_x, by, wide, bh, u(8.0), PINK, 1.0);
                    c.text_mid(Face::Semi, u(14.0), control_x + wide / 2.0, rm + u(5.0), &text, INK);
                }
                RowKind::Key { .. } => {
                    c.fill(control_x, by, wide, bh, u(8.0), INSET, 0.7);
                    c.frame(control_x, by, wide, bh, u(8.0), one, if selected { ORANGE } else { BORDER_STRONG });
                    c.text_mid(Face::Semi, u(14.0), control_x + wide / 2.0, rm + u(5.0), &text, if selected { ORANGE } else { FG });
                }
                _ => {
                    c.frame(control_x, by, wide, bh, u(8.0), one, ORANGE);
                    c.text_mid(Face::Semi, u(14.0), control_x + wide / 2.0, rm + u(5.0), &text, ORANGE);
                }
            }
            hits.push((Zone::Is(Hit::Choice(slot, 0)), [control_x, y, control_x + wide, y + row_h]));
            continue;
        }
        if n <= 3 {
            let gap = u(6.0);
            let bw = (control_w - gap * (n - 1) as f32) / n as f32;
            for (i, choice) in row.choices.iter().enumerate() {
                let bx = control_x + i as f32 * (bw + gap);
                let (by, bh) = (rm - u(17.0), u(34.0));
                let bpx = u(if view.compact { 12.0 } else { 13.0 });
                let text = fit(Face::Semi, bpx, choice, bw - u(4.0));
                if i == at {
                    c.fill(bx, by, bw, bh, u(8.0), live, 1.0);
                    c.text_mid(Face::Semi, bpx, bx + bw / 2.0, rm + u(4.5), &text, INK);
                } else {
                    c.frame(bx, by, bw, bh, u(8.0), one, BORDER_STRONG);
                    c.text_mid(Face::Semi, bpx, bx + bw / 2.0, rm + u(4.5), &text, SOFT);
                }
                hits.push((Zone::Is(Hit::Choice(slot, i)), [bx, y, bx + bw, y + row_h]));
            }
        } else {
            let (th, knob) = (u(6.0), u(10.0));
            let (sx, sw) = (control_x + knob, control_w - 2.0 * knob);
            c.fill(sx - th / 2.0, rm - th / 2.0, sw + th, th, th / 2.0, BORDER, 1.0);
            let t = at as f32 / (n - 1) as f32;
            if t > 0.0 {
                if row.fixed {
                    c.fill(sx - th / 2.0, rm - th / 2.0, sw * t + th, th, th / 2.0, MUTED, 1.0);
                } else {
                    c.round(sx - th / 2.0, rm - th / 2.0, sw * t + th, th, th / 2.0, 0.0, 1.0, |g| mix(PINK, ORANGE, g));
                }
            }
            let kx = sx + sw * t;
            c.fill(kx - knob, rm - knob, 2.0 * knob, 2.0 * knob, knob, live, 1.0);
            c.fill(kx - knob + u(3.0), rm - knob + u(3.0), 2.0 * (knob - u(3.0)), 2.0 * (knob - u(3.0)), knob, WHITE, 1.0);
            hits.push((Zone::Slider(slot, n), [sx, y, sx + sw, y + row_h]));
        }
        let colour = if row.fixed { MUTED } else if row.changed { ORANGE } else { MUTED };
        let value = fit(Face::Cond, u(19.0), &row.value, value_w);
        c.text_right(Face::Cond, u(19.0), list_r - u(18.0), rm + u(6.5), &value, colour);
    }

    // The side panel.
    if !view.compact {
        let (ix, iy, ih) = (list_r + u(24.0), body_y, body_b - body_y);
        c.fill(ix, iy, info_w, ih, u(12.0), INSET, 0.55);
        c.frame(ix, iy, info_w, ih, u(12.0), one, BORDER);
        let (tx, tw) = (ix + u(20.0), info_w - u(40.0));
        let mut y = iy + u(20.0);
        for line in wrap(Face::Cond, u(28.0), &view.info.label.to_uppercase(), tw).iter().take(3) {
            y += u(28.0);
            c.text(Face::Cond, u(28.0), tx, y, line, FG, u(0.5));
        }
        y += u(42.0);
        c.text(Face::Cond, u(34.0), tx, y, &fit(Face::Cond, u(34.0), &view.info.value, tw), ORANGE, 0.0);
        y += u(12.0);
        // What is below the description, from the panel's bottom up.
        let facts_h = view.info.facts.len() as f32 * u(22.0) + u(14.0);
        let note_lines = if view.info.note.is_empty() { Vec::new() } else { wrap(Face::Body, u(13.0), &view.info.note, tw) };
        let bottom = iy + ih - u(18.0);
        let facts_y = bottom - facts_h - note_lines.len() as f32 * u(18.0);
        for line in wrap(Face::Body, u(15.0), &view.info.about, tw) {
            y += u(21.5);
            if y > facts_y - u(60.0) {
                break;
            }
            c.text(Face::Body, u(15.0), tx, y, &line, [214, 211, 222], 0.0);
        }
        // The choices, the current one lit.
        if !view.info.options.is_empty() && y + u(60.0) < facts_y {
            y += u(30.0);
            c.text(Face::Cond, u(14.0), tx, y, &view.info.options_title.to_uppercase(), MUTED, u(2.0));
            y += u(12.0);
            let (mut cx, chip_h) = (tx, u(26.0));
            for (text, current) in &view.info.options {
                let cw = text_width(Face::Semi, u(13.0), text, 0.0) + u(18.0);
                if cx + cw > tx + tw {
                    cx = tx;
                    y += chip_h + u(6.0);
                }
                if y + chip_h > facts_y - u(6.0) {
                    break;
                }
                if *current {
                    c.fill(cx, y, cw, chip_h, u(6.0), PINK, 0.14);
                    c.frame(cx, y, cw, chip_h, u(6.0), one, ORANGE);
                } else {
                    c.frame(cx, y, cw, chip_h, u(6.0), one, BORDER);
                }
                c.text(Face::Semi, u(13.0), cx + u(9.0), y + u(17.5), text, if *current { ORANGE } else { [157, 154, 168] }, 0.0);
                cx += cw + u(6.0);
            }
        }
        c.rect(tx, facts_y, tw, one, BORDER, 1.0);
        let mut fy = facts_y + u(14.0);
        for (name, value, warn) in &view.info.facts {
            fy += u(22.0);
            let nw = c.text(Face::Body, u(13.0), tx, fy - u(6.0), name, MUTED, 0.0);
            let value = fit(Face::Semi, u(13.0), value, tw - nw - u(12.0));
            c.text_right(Face::Semi, u(13.0), tx + tw, fy - u(6.0), &value, if *warn { ORANGE } else { FG });
        }
        for line in &note_lines {
            fy += u(18.0);
            c.text(Face::Body, u(13.0), tx, fy - u(4.0), line, ORANGE, 0.0);
        }
    }

    // A line around the panel.
    c.rect(0.0, hf - one, wf, one, BORDER, 1.0);
    c.rect(0.0, 0.0, one, hf, BORDER, 1.0);
    c.rect(wf - one, 0.0, one, hf, BORDER, 1.0);

    *held(&LAYOUT) = Some(Layout {
        out: (out_w, out_h),
        origin: (((out_w - w) / 2) as i32, ((out_h - h) / 2) as i32),
        hits,
    });
    // See-through: the corners rounded off.
    if let Some(cover) = c.cover.as_mut() {
        let r = u(16.0);
        let (wi, hi) = (w as i32, h as i32);
        for y in 0..(r.ceil() as i32).min(hi) {
            for x in 0..(r.ceil() as i32).min(wi) {
                let d = (r - (x as f32 + 0.5)).hypot(r - (y as f32 + 0.5)) - r;
                let keep = (0.5 - d).clamp(0.0, 1.0);
                if keep < 1.0 {
                    for (px, py) in [(x, y), (wi - 1 - x, y), (x, hi - 1 - y), (wi - 1 - x, hi - 1 - y)] {
                        let at = (py * wi + px) as usize;
                        cover[at] = (f32::from(cover[at]) * keep) as u8;
                    }
                }
            }
        }
    }
    (Picture { width: w, height: h, pixels: c.px }, c.cover)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(fr: bool, compact: bool) -> MenuView {
        let choices = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let row = |label: &str, value: &str, list: &[&str], at: usize| RowView {
            kind: RowKind::Choices,
            label: label.to_owned(),
            value: value.to_owned(),
            choices: choices(list),
            at,
            changed: at != 0,
            fixed: false,
        };
        let onoff = ["Défaut", "Désactivé", "Activé"];
        MenuView {
            fr,
            compact,
            glass: !compact,
            subtitle: "Réglages en jeu".to_owned(),
            tabs: ["Affichage", "Upscaling", "Monde", "Effets", "Avancé", "Commandes", "Touches"]
                .iter()
                .enumerate()
                .map(|(i, t)| Tab { text: (*t).to_owned(), changed: [2, 5, 3, 2, 1, 0, 0][i] })
                .collect(),
            tab: 1,
            heading: "Upscaling".to_owned(),
            heading_note: "1–10 / 10".to_owned(),
            rows: vec![
                row("Upscaler", "DLSS", &["Défaut", "Désactivé", "DLSS", "FSR", "XeSS"], 2),
                row("Mode de l'upscaler", "Performance", &["a", "b", "c", "d", "e", "f", "g"], 2),
                row("Netteté de l'upscaler", "Défaut", &["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"], 0),
                row("Filtre de netteté DLSS", "Défaut", &["Défaut", "RCAS", "CAS"], 0),
                row("Ray Reconstruction", "Activé", &onoff, 2),
                row("Génération d'images", "2x", &["Défaut", "Désactivé", "2x", "3x", "4x"], 2),
                row("Générateur d'images", "DLSS", &["Défaut", "DLSS", "FSR", "XeSS"], 1),
                row("NVIDIA Reflex", "Boost", &["Défaut", "Désactivé", "Activé", "Boost"], 3),
                row("Échelle de rendu (du jeu)", "Défaut", &["a", "b", "c", "d", "e", "f"], 0),
                row("Anticrénelage temporel", "Défaut", &["Défaut", "0", "1", "2"], 0),
            ],
            selected: 1,
            info: Info {
                label: "Mode de l'upscaler".to_owned(),
                value: "Performance".to_owned(),
                about: "Taille de rendu avant agrandissement : d'ultra performance (un tiers de la sortie) à natif. Plus bas = plus rapide et plus flou.".to_owned(),
                options_title: "Options disponibles".to_owned(),
                options: ["Défaut", "Ultra perf.", "Performance", "Équilibré", "Qualité", "Ultra qualité", "Natif"]
                    .iter()
                    .enumerate()
                    .map(|(i, t)| ((*t).to_owned(), i == 2))
                    .collect(),
                facts: vec![
                    ("Prise d'effet".to_owned(), "Immédiate".to_owned(), false),
                    ("État".to_owned(), "Modifié".to_owned(), false),
                    ("Clé".to_owned(), "upscaler_mode".to_owned(), false),
                ],
                note: String::new(),
            },
            file_note: "Chaque changement est écrit aussitôt dans settings.ini.".to_owned(),
            hints: [("↑ ↓", "Naviguer"), ("← →", "Régler"), ("Entrée", "Valider"), ("Tab", "Catégorie"), ("L", "Langue"), ("C", "Compact"), ("F10", "Fermer")]
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect(),
        }
    }

    /// Writes the menu's drawings as PPM files into `LARP_MENU_PREVIEW_DIR`
    /// (nothing without it), and checks the layout answers for its parts.
    #[test]
    fn the_menu_draws_and_answers_for_its_parts() {
        for (name, compact, (ow, oh)) in [("large", false, (2560u32, 1440u32)), ("compact", true, (1920, 1080))] {
            let mut view = sample(true, compact);
            if compact {
                // The keys' tab: a key cap for each action, one listening, and a button.
                let key = |label: &str, value: &str, listening: bool| RowView {
                    kind: RowKind::Key { listening },
                    label: label.to_owned(),
                    value: value.to_owned(),
                    choices: Vec::new(),
                    at: 0,
                    changed: false,
                    fixed: false,
                };
                view.tab = 6;
                view.heading = "Touches".to_owned();
                view.rows = vec![
                    key("Avancer / Accélérer", "W", false),
                    key("Tirer", "Appuie sur une touche…", true),
                    key("Recharger / Annuler", "R, Backspace", false),
                    RowView { kind: RowKind::Button, ..key("Tout remettre par défaut", "Réinitialiser", false) },
                ];
            }
            let (picture, cover) = raster(&view, ow, oh);
            assert_eq!(cover.is_some(), view.glass);
            if let Some(cover) = &cover {
                // The corner is cut away, the ground faint, the text whole.
                assert_eq!(cover[0], 0);
                assert!(cover.iter().any(|&c| c == GLASS_GROUND) && cover.iter().any(|&c| c == 255));
            }
            assert!(picture.width <= ow && picture.height <= oh);
            assert_eq!(picture.pixels.len(), (picture.width * picture.height) as usize);
            assert!(matches!(hit(0.5, 0.5), Some(Hit::Row(_) | Hit::Choice(..)) | None));
            if let Some(dir) = std::env::var_os("LARP_MENU_PREVIEW_DIR") {
                let mut bytes = format!("P6\n{} {}\n255\n", picture.width, picture.height).into_bytes();
                bytes.extend(picture.pixels.iter().flatten());
                std::fs::write(std::path::Path::new(&dir).join(format!("menu-{name}.ppm")), bytes).unwrap();
                if let Some(cover) = &cover {
                    let mut bytes = format!("P5\n{} {}\n255\n", picture.width, picture.height).into_bytes();
                    bytes.extend(cover);
                    std::fs::write(std::path::Path::new(&dir).join(format!("menu-{name}-cover.pgm")), bytes).unwrap();
                }
            }
        }
    }
}
