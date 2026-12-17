//! The performance panel (F9) in the settings menu's style: the rows of the
//! text panel (`overlay::perf`) as they are, on a card of their own layout.
//! The frame rate stands large, what frame generation shows beside it.

use super::super::{Band, Panel, Row, Span, Tone};
use super::*;

/// The card before scaling: its width, and around its rows.
const WIDE: f32 = 272.0;
const PAD: f32 = 14.0;
const GROUND: Rgb = [15, 12, 19];
const GOOD: Rgb = [74, 222, 128];
const BAD: Rgb = [255, 92, 92];

fn colour(tone: Tone) -> Rgb {
    match tone {
        Tone::Heading => WHITE,
        Tone::Text | Tone::Value => FG,
        Tone::Dim => MUTED,
        Tone::Fixed | Tone::Later => ORANGE,
        Tone::Now => GOOD,
        Tone::Rgb(c) => c,
    }
}

fn tall(band: &Band) -> f32 {
    match band {
        Band::Head => 46.0,
        Band::Bars(_) => 48.0,
        Band::Rule => 12.0,
        Band::Meter { thick, .. } => f32::from(*thick) + 4.0,
        _ => 21.0,
    }
}

/// `panel` at `u` pixels for one before scaling.
pub(in crate::overlay) fn raster(panel: &Panel, u: f32) -> Picture {
    let rows: f32 = panel.rows.iter().map(|r| tall(&r.band)).sum();
    let (w, h) = ((WIDE * u).round().max(1.0), ((rows + 2.0 * PAD - 4.0) * u).round().max(1.0));
    let mut c = Canvas { w: w as i32, h: h as i32, px: vec![GROUND; (w * h) as usize], cover: None };
    c.frame(0.0, 0.0, w, h, 0.0, u.round().max(1.0), BORDER);
    // The menu's pink to orange, down the left side.
    let side = (3.0 * u).round().max(2.0);
    for y in 0..c.h {
        c.rect(0.0, y as f32, side, 1.0, mix(PINK, ORANGE, y as f32 / h), 1.0);
    }
    let (left, right) = (side + PAD * u, w - PAD * u);
    let mut y = (PAD - 4.0) * u;
    for row in &panel.rows {
        let high = tall(&row.band) * u;
        match &row.band {
            Band::Head => head(&mut c, row, left, right, y, u),
            Band::Bars(bars) => graph(&mut c, bars, left, right, y + 4.0 * u, high - 12.0 * u, u),
            Band::Rule => c.rect(left, y + high / 2.0, right - left, u.round().max(1.0), BORDER, 1.0),
            Band::Meter { parts, mark, thick } => {
                let (top, deep) = (y + u, (f32::from(*thick) * u).max(1.0));
                let along = |v: u64| left + (right - left) * v.min(u64::from(u16::MAX)) as f32 / f32::from(u16::MAX);
                c.rect(left, top, right - left, deep, BORDER, 1.0);
                let mut at = 0u64;
                for &(len, colour) in parts {
                    let next = at + u64::from(len);
                    c.rect(along(at), top, along(next) - along(at), deep, colour, 1.0);
                    at = next;
                }
                if let Some(mark) = mark {
                    let one = u.round().max(1.0);
                    c.rect(along(u64::from(*mark)).min(right - one), y, one, deep + 2.0 * u, FG, 1.0);
                }
            }
            _ => line(&mut c, &row.spans, left, right, y + high / 2.0 + 5.2 * u, u),
        }
        y += high;
    }
    Picture { width: w as u32, height: h as u32, pixels: c.px }
}

/// The rate, what it is, what is shown with frame generation, and at the
/// right the frame's time.
fn head(c: &mut Canvas, row: &Row, left: f32, right: f32, y: f32, u: f32) {
    let Some((rate, rest)) = row.spans.split_first() else { return };
    let base = y + 35.0 * u;
    let at = left + c.text(Face::Cond, 46.0 * u, left, base, &rate.text, colour(rate.tone), 0.0) + 8.0 * u;
    let shown = rest.iter().find_map(|s| s.text.strip_prefix('(')?.strip_suffix(')'));
    match shown {
        Some(shown) => {
            c.text(Face::Semi, 12.5 * u, at, y + 17.0 * u, "FPS", MUTED, 0.0);
            let n = c.text(Face::Cond, 20.0 * u, at, base, shown, ORANGE, 0.0);
            c.text(Face::Semi, 12.5 * u, at + n + 4.0 * u, base, "FG", MUTED, 0.0);
        }
        None => {
            c.text(Face::Semi, 14.0 * u, at, base, "FPS", MUTED, 0.0);
        }
    }
    if let Some(time) = rest.iter().find(|s| s.text.ends_with(" ms")) {
        c.text_right(Face::Semi, 17.0 * u, right, base, &time.text, FG);
    }
}

/// The frames' times: pink to orange, a hitch in red.
fn graph(c: &mut Canvas, bars: &[(u8, Tone)], left: f32, right: f32, top: f32, high: f32, u: f32) {
    let step = 2.0 * u;
    let shown = bars.len().min(((right - left) / step) as usize);
    c.rect(left, top + high, right - left, u.round().max(1.0), BORDER, 1.0);
    for (i, &(value, tone)) in bars[bars.len() - shown..].iter().rev().enumerate() {
        let x1 = (right - step * i as f32).round();
        let x0 = (right - step * (i + 1) as f32).round();
        let up = (f32::from(value) / 255.0 * high).round().max(1.0);
        let c0 = if tone == Tone::Fixed { BAD } else { mix(PINK, ORANGE, (x0 - left) / (right - left)) };
        c.rect(x0, top + high - up, x1 - x0, up, c0, 0.9);
    }
}

/// What starts the row at the left, the rest at the right.
fn line(c: &mut Canvas, spans: &[Span], left: f32, right: f32, base: f32, u: f32) {
    let px = 15.0 * u;
    let mut room = left;
    for s in spans {
        if s.column == 0 {
            room = left + c.text(Face::Body, px, left, base, &s.text, colour(s.tone), 0.0) + 8.0 * u;
        } else {
            let text = fit(Face::Semi, px, &s.text, right - room);
            c.text_right(Face::Semi, px, right, base, &text, colour(s.tone));
        }
    }
}

/// A short message (the pipelines' progress, an alert): its sign, its title
/// large enough to be read while playing, then what helps. As wide as its
/// words; within the text panel's size, which the fit to the screen goes by.
pub(in crate::overlay) fn notice(panel: &Panel, u: f32) -> Picture {
    const SIGN: f32 = 34.0;
    let edge = 10.0 * u;
    let texts: Vec<&Row> = panel.rows.iter().filter(|r| !r.spans.is_empty()).collect();
    let meter = panel.rows.iter().find_map(|r| match &r.band {
        Band::Meter { parts, .. } => Some(parts),
        _ => None,
    });
    let sizes = [(Face::Semi, 20.0, 24.0), (Face::Body, 16.5, 21.0), (Face::Body, 14.0, 18.0)];
    let wide = |row: &Row, (face, px, _): (Face, f32, f32)| {
        let gaps = row.spans.len().saturating_sub(1) as f32 * 14.0 * u;
        row.spans.iter().map(|s| text_width(face, px * u, &s.text, 0.0)).sum::<f32>() + gaps
    };
    let mut words = texts.iter().zip(sizes).map(|(r, s)| wide(r, s)).fold(0.0, f32::max);
    if meter.is_some() {
        words = words.max(300.0 * u);
    }
    let tall: f32 = texts.iter().zip(sizes).map(|(_, (.., h))| h).sum();
    let inner = (tall + if meter.is_some() { 8.0 } else { 0.0 }).max(if texts.len() > 1 { SIGN } else { 28.0 });
    let sign = SIGN.min(inner) * u;
    let w = (edge + sign + 12.0 * u + words + 16.0 * u).ceil().max(1.0);
    let h = ((inner + 18.0) * u).floor().max(1.0);
    let mut c = Canvas { w: w as i32, h: h as i32, px: vec![GROUND; (w * h) as usize], cover: None };
    c.frame(0.0, 0.0, w, h, 0.0, u.round().max(1.0), BORDER);

    // Pink to orange with nothing wrong; an alert has its own colour.
    let own = match texts.first().and_then(|r| r.spans.first()).map(|s| s.tone) {
        Some(Tone::Rgb(c)) => Some(c),
        _ => None,
    };
    let hue = |t: f32| own.unwrap_or_else(|| mix(PINK, ORANGE, t));
    let top = (h - sign) / 2.0;
    c.round(edge, top, sign, sign, 7.0 * u, 0.0, 1.0, hue);
    let letter = if own.is_some() { "!" } else { "V" };
    c.text_mid(Face::Logo, sign * 0.62, edge + sign / 2.0, top + sign * 0.72, letter, INK);

    let left = edge + sign + 12.0 * u;
    let right = left + words;
    let mut y = (h - (tall + if meter.is_some() { 8.0 } else { 0.0 }) * u) / 2.0;
    for (n, (row, (face, px, high))) in texts.iter().zip(sizes).enumerate() {
        let base = y + high * u * 0.75;
        let mut x = left;
        for (i, s) in row.spans.iter().enumerate() {
            let tone = match (n, s.tone) {
                (0, Tone::Rgb(_)) => WHITE,
                (1, _) => SOFT,
                (2, _) => MUTED,
                (_, tone) => colour(tone),
            };
            if i > 0 && meter.is_some() {
                c.text_right(face, px * u, right, base, &s.text, tone);
            } else {
                x += c.text(face, px * u, x, base, &s.text, tone, 0.0) + 14.0 * u;
            }
        }
        y += high * u;
        if n == 0 && let Some(parts) = meter {
            let deep = (4.0 * u).round().max(2.0);
            c.rect(left, y + u, right - left, deep, BORDER, 1.0);
            let done: u64 = parts.iter().map(|&(len, _)| u64::from(len)).sum();
            let long = (right - left) * done.min(u64::from(u16::MAX)) as f32 / f32::from(u16::MAX);
            for i in 0..long.round() as i32 {
                c.rect(left + i as f32, y + u, 1.0, deep, hue(i as f32 / (right - left)), 1.0);
            }
            y += 8.0 * u;
        }
    }
    Picture { width: w as u32, height: h as u32, pixels: c.px }
}

/// Writes `p` into `LARP_MENU_PREVIEW_DIR`, if it is set.
#[cfg(test)]
pub(in crate::overlay) fn keep(name: &str, p: &Picture) {
    if let Some(dir) = std::env::var_os("LARP_MENU_PREVIEW_DIR") {
        let mut bytes = format!("P6\n{} {}\n255\n", p.width, p.height).into_bytes();
        bytes.extend(p.pixels.iter().flatten());
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), bytes).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(column: u16, text: &str, tone: Tone) -> Span {
        Span { column, text: text.into(), tone }
    }
    fn row(label: &str, value: &str, tone: Tone) -> Row {
        Row { band: Band::Plain, spans: vec![span(0, label, Tone::Dim), span(10, value, tone)] }
    }

    /// Writes the cards as PPM files into `LARP_MENU_PREVIEW_DIR` (nothing
    /// without it), and checks that all is drawn within them.
    #[test]
    fn the_card_holds_both_sizes_of_the_panel() {
        let head = |shown: Option<&str>| {
            let mut spans = vec![span(0, "60", Tone::Heading)];
            spans.extend(shown.map(|s| span(5, s, Tone::Now)));
            spans.extend([span(11, "fps", Tone::Dim), span(23, "16.7 ms", Tone::Value)]);
            Row { band: Band::Head, spans }
        };
        let small = vec![head(Some("(120)")), row("Render", "1706x960 > 2560x1440", Tone::Value), row("1% low", " 52 fps   19.2 ms", Tone::Value)];
        let bars = (0..120u32).map(|i| if i == 70 { (240, Tone::Fixed) } else { (110 + (i * 37 % 23) as u8, Tone::Value) }).collect();
        let mut full = small.clone();
        full[0] = head(None);
        full.insert(2, Row { band: Band::Bars(bars), spans: Vec::new() });
        full.extend([
            row("0.1% low", " 41 fps   24.4 ms", Tone::Value),
            row("Limiter", "frame cap (60)", Tone::Text),
            row("GPU", "78%  12 MB/frame", Tone::Value),
            row("CPU", "41%  PC 93%", Tone::Fixed),
            row("VRAM", "used 10.0  target 8.0 GB", Tone::Value),
            Row { band: Band::Meter { parts: vec![(20000, [249, 115, 22]), (9000, [251, 191, 36])], mark: Some(50000), thick: 4 }, spans: Vec::new() },
            row("pipelines", "89034", Tone::Value),
        ]);
        for (name, rows, u) in [("simple", small, 1.0), ("full", full, 1.0)] {
            let panel = Panel { columns: 30, rows };
            for u in [0.5, 0.75, u, 2.25] {
                let p = raster(&panel, u);
                assert_eq!(p.pixels.len(), (p.width * p.height) as usize);
                // The old layout's size is what the fit to the screen goes by.
                let (w, h) = super::super::super::size(&panel, &super::super::super::Look::corner(u));
                assert!(p.width as f32 <= w as f32 * u + 1.0 && p.height as f32 <= h as f32 * u + 1.0, "{name} at {u}");
            }
            keep(&format!("fps-{name}"), &raster(&panel, u));
        }
    }

    #[test]
    fn the_progress_card_fits_its_room() {
        let bar = Row { band: Band::Meter { parts: vec![(32000, PINK)], mark: None, thick: 4 }, spans: Vec::new() };
        let title = Row { band: Band::Plain, spans: vec![span(0, "Préparation des shaders", Tone::Text), span(28, "123456 / 234567", Tone::Value)] };
        let low = Row { band: Band::Plain, spans: vec![span(0, "Peu de mémoire libre : plus lent que d'habitude", Tone::Value)] };
        for (name, rows) in [("progress", vec![title.clone(), bar.clone()]), ("progress-low", vec![title, bar, low])] {
            let panel = Panel { columns: 40, rows };
            for u in [0.5, 0.75, 1.5] {
                let p = notice(&panel, u);
                let (w, h) = super::super::super::size(&panel, &super::super::super::Look::corner(u));
                assert!(p.width as f32 <= w as f32 * u && p.height as f32 <= h as f32 * u + 1.0, "{name} {}x{} at {u}", p.width, p.height);
            }
            keep(name, &notice(&panel, 0.75));
        }
    }
}
