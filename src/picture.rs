//! Picture modes: how Calvary's pixels become terminal cells.
//!
//! Every view draws pixels (the follow view, the sprites, the strategy map,
//! the globe, the pictures), and a mode decides how many go into one cell:
//!
//! - Half blocks (`▀`): 1x2, each pixel its own colour. Every terminal.
//! - Quadrants (`▚`, Block Elements): 2x2, two colours a cell. Every
//!   terminal that draws `▀` draws these.
//! - Sextants (Symbols for Legacy Computing, U+1FB00): 2x3, two colours.
//! - Octants (Unicode 16, U+1CD00): 2x4, two colours, square pixels.
//! - Mosaic (`mosaic.rs`, from Another Rift): 4x6 samples, two colours, drawn
//!   with whichever block, sextant or slanted wedge (Symbols for Legacy
//!   Computing) fits them best, so slopes come out as slopes.
//!
//! With more than two pixel colours in a cell, the encoder looks for the pair
//! of colours that leaves the least error (each pixel goes to the nearer of
//! the two; sprite pixels can weigh more than the ground behind them, so a
//! barrel survives), and paints each side in the mean of its pixels. The
//! glyph tables are ratatui's (`symbols::pixel`), bits in row-major order,
//! checked against the Unicode 16 names.

use crate::mosaic;
use crate::terrain::Rgb;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::symbols::pixel::{OCTANTS, QUADRANTS, SEXTANTS};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Picture {
    Half,
    Quadrant,
    Sextant,
    Octant,
    Mosaic,
}

pub const ALL: [Picture; 5] = [Picture::Half, Picture::Quadrant, Picture::Sextant, Picture::Octant, Picture::Mosaic];

/// The most pixels a cell has in any mode.
pub const MOST: usize = mosaic::N;

impl Picture {
    /// Pixels per cell, across and down.
    pub fn grid(self) -> (usize, usize) {
        match self {
            Picture::Half => (1, 2),
            Picture::Quadrant => (2, 2),
            Picture::Sextant => (2, 3),
            Picture::Octant => (2, 4),
            Picture::Mosaic => (mosaic::SX, mosaic::SY),
        }
    }

    /// Square pixels per column (and twice as many a row) for views that
    /// render square pixels first (the follow view); the mode takes the mean
    /// over its own grid, so half blocks come out smoothed.
    pub fn square(self) -> usize {
        if self == Picture::Mosaic {
            4
        } else {
            2
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Picture::Half => "half",
            Picture::Quadrant => "quadrant",
            Picture::Sextant => "sextant",
            Picture::Octant => "octant",
            Picture::Mosaic => "mosaic",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Picture::Half => "half blocks",
            Picture::Quadrant => "quadrants",
            Picture::Sextant => "sextants",
            Picture::Octant => "octants",
            Picture::Mosaic => "mosaic",
        }
    }

    pub fn parse(s: &str) -> Option<Picture> {
        let s = s.trim().to_ascii_lowercase();
        ALL.into_iter().find(|p| p.name() == s || p.label() == s || format!("{}s", p.name()) == s)
    }

    pub fn next(self) -> Picture {
        ALL[(ALL.iter().position(|&p| p == self).unwrap_or(0) + 1) % ALL.len()]
    }

    pub fn prev(self) -> Picture {
        ALL[(ALL.iter().position(|&p| p == self).unwrap_or(0) + ALL.len() - 1) % ALL.len()]
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Picture {
    ALL[CURRENT.load(Ordering::Relaxed) as usize % ALL.len()]
}

pub fn set(p: Picture) {
    CURRENT.store(ALL.iter().position(|&q| q == p).unwrap_or(0) as u8, Ordering::Relaxed);
}

/// The saved picture mode, if any (`picture = quadrant` in settings.txt,
/// beside the campaign's progress).
pub fn load() {
    if let Some(p) = crate::settings::get("picture").as_deref().and_then(Picture::parse) {
        set(p);
    }
}

/// Choose a mode and remember it.
pub fn choose(p: Picture) {
    set(p);
    log::info!("picture {}", p.name());
    crate::settings::put("picture", p.name());
}

fn dist(a: Rgb, b: Rgb) -> u32 {
    let d = |x: u8, y: u8| (x as i32 - y as i32).pow(2) as u32;
    2 * d(a.0, b.0) + 4 * d(a.1, b.1) + 3 * d(a.2, b.2)
}

/// One cell from its pixels (row-major, `p.grid()` of them) and how much
/// each counts: the glyph, its ink and its paper, each side the mean of
/// its pixels (smooth, for pictures and the 3D views).
pub fn encode(p: Picture, sub: &[Rgb], weight: &[u32]) -> (char, Rgb, Rgb) {
    encode_as(p, sub, weight, false)
}

/// As `encode`, but `exact` paints each side in the chosen colour itself
/// rather than the mean: sprites keep their palette instead of turning
/// muddy where a third colour falls in with one side.
pub fn encode_as(p: Picture, sub: &[Rgb], weight: &[u32], exact: bool) -> (char, Rgb, Rgb) {
    if p == Picture::Half {
        return ('▀', sub[0], sub[1]);
    }
    if p == Picture::Mosaic {
        let (ch, fg, bg) = mosaic::best(sub, weight);
        let near = |c: Rgb| if exact { sub.iter().copied().min_by_key(|&s| dist(s, c)).unwrap_or(c) } else { c };
        return (ch, near(fg), near(bg));
    }
    let n = sub.len();
    let mut distinct: [Rgb; 8] = [(0, 0, 0); 8];
    let mut k = 0;
    for &c in sub {
        if !distinct[..k].contains(&c) {
            distinct[k] = c;
            k += 1;
        }
    }
    if k == 1 {
        return (' ', sub[0], sub[0]);
    }
    // the pair of colours that leaves the least error
    let (mut best, mut best_err) = ((distinct[0], distinct[1]), u64::MAX);
    if k > 2 {
        for i in 0..k {
            for j in i + 1..k {
                let (a, b) = (distinct[i], distinct[j]);
                let err: u64 = (0..n).map(|m| weight[m] as u64 * dist(sub[m], a).min(dist(sub[m], b)) as u64).sum();
                if err < best_err {
                    best_err = err;
                    best = (a, b);
                }
            }
        }
    }
    let mut mask = 0usize;
    let (mut ink, mut paper) = ([0u64; 4], [0u64; 4]);
    for m in 0..n {
        let c = sub[m];
        let w = weight[m].max(1) as u64;
        let acc = if dist(c, best.0) <= dist(c, best.1) {
            mask |= 1 << m;
            &mut ink
        } else {
            &mut paper
        };
        acc[0] += c.0 as u64 * w;
        acc[1] += c.1 as u64 * w;
        acc[2] += c.2 as u64 * w;
        acc[3] += w;
    }
    let mean = |a: [u64; 4]| if a[3] == 0 { (0, 0, 0) } else { ((a[0] / a[3]) as u8, (a[1] / a[3]) as u8, (a[2] / a[3]) as u8) };
    let (fg, bg) = if exact { best } else { (mean(ink), mean(paper)) };
    let full = (1usize << n) - 1;
    if mask == 0 {
        return (' ', bg, bg);
    }
    if mask == full {
        return (' ', fg, fg);
    }
    let ch = match p {
        Picture::Quadrant => QUADRANTS[mask],
        Picture::Sextant => SEXTANTS[mask],
        Picture::Octant => OCTANTS[mask],
        Picture::Half | Picture::Mosaic => unreachable!(),
    };
    (ch, fg, bg)
}

/// Write one encoded cell.
pub fn put(buf: &mut Buffer, x: u16, y: u16, cell: (char, Rgb, Rgb)) {
    if let Some(c) = buf.cell_mut((x, y)) {
        let (ch, fg, bg) = cell;
        c.set_char(ch).set_fg(Color::Rgb(fg.0, fg.1, fg.2)).set_bg(Color::Rgb(bg.0, bg.1, bg.2));
    }
}

/// Draw a frame of square pixels, `s` per column and `2s` per row of
/// `area` (`px` is `area.width * s` wide), in mode `p`: each of the mode's
/// pixels is the area-weighted mean of the square pixels it covers.
pub fn blit_square(buf: &mut Buffer, area: Rect, px: &[Rgb], s: usize, p: Picture) {
    let w = area.width as usize * s;
    let (nx, ny) = p.grid();
    // the square pixels' share of each of the mode's pixels, along one axis
    let spans = |cells: usize, n: usize| -> Vec<Vec<(usize, f32)>> {
        (0..n)
            .map(|i| {
                let (a, b) = (i as f32 * cells as f32 / n as f32, (i + 1) as f32 * cells as f32 / n as f32);
                (a.floor() as usize..b.ceil() as usize).map(|k| (k, (b.min(k as f32 + 1.0) - a.max(k as f32)).max(0.0))).filter(|&(_, f)| f > 1e-4).collect()
            })
            .collect()
    };
    let (xs, ys) = (spans(s, nx), spans(2 * s, ny));
    put_all(buf, area, p, |col, row, sub| {
        for j in 0..ny {
            for i in 0..nx {
                let (mut r, mut g, mut b, mut t) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for &(yk, fy) in &ys[j] {
                    for &(xk, fx) in &xs[i] {
                        let c = px[(row * 2 * s + yk) * w + col * s + xk];
                        let f = fx * fy;
                        r += c.0 as f32 * f;
                        g += c.1 as f32 * f;
                        b += c.2 as f32 * f;
                        t += f;
                    }
                }
                sub[j * nx + i] = ((r / t + 0.5) as u8, (g / t + 0.5) as u8, (b / t + 0.5) as u8);
            }
        }
        true
    });
}

/// Encode every cell of `area` that `fill` gives pixels to (it returns
/// false for a cell with nothing in it), over the cores in bands of rows
/// where that pays: matching a mosaic cell costs far more than the others.
/// Returns the cells left out.
fn put_all(buf: &mut Buffer, area: Rect, p: Picture, fill: impl Fn(usize, usize, &mut [Rgb]) -> bool + Sync) -> Vec<(u16, u16)> {
    let (cols, rows) = (area.width as usize, area.height as usize);
    let n = p.grid().0 * p.grid().1;
    let mut cells = vec![None; cols * rows];
    if cells.is_empty() {
        return Vec::new();
    }
    let band = |from: usize, part: &mut [Option<(char, Rgb, Rgb)>]| {
        let mut sub = [(0u8, 0u8, 0u8); MOST];
        for (k, cell) in part.iter_mut().enumerate() {
            if fill(k % cols, from + k / cols, &mut sub[..n]) {
                *cell = Some(encode(p, &sub[..n], &[1; MOST][..n]));
            }
        }
    };
    let threads = if p == Picture::Mosaic { std::thread::available_parallelism().map_or(1, |n| n.get()).min(8) } else { 1 };
    let per = rows.div_ceil(threads);
    if threads == 1 {
        band(0, &mut cells);
    } else {
        std::thread::scope(|sc| {
            for (i, part) in cells.chunks_mut(per * cols).enumerate() {
                let band = &band;
                sc.spawn(move || band(i * per, part));
            }
        });
    }
    let mut left = Vec::new();
    for (k, cell) in cells.into_iter().enumerate() {
        let (x, y) = (area.x + (k % cols) as u16, area.y + (k / cols) as u16);
        match cell {
            Some(c) => put(buf, x, y, c),
            None => left.push((x, y)),
        }
    }
    left
}

/// Draw a cell grid from a colour function over the mode's pixels: `at(x,
/// y)` is given the pixel's centre in half-block pixel units (one per
/// column across, two per row down) and returns its colour, or None for
/// nothing there. Cells with nothing anywhere are left to `empty`.
pub fn blit_fn(buf: &mut Buffer, area: Rect, p: Picture, at: impl Fn(f32, f32) -> Option<Rgb> + Sync, mut empty: impl FnMut(&mut Buffer, u16, u16)) {
    let (nx, ny) = p.grid();
    let left = put_all(buf, area, p, |col, row, sub| {
        let mut any = false;
        for j in 0..ny {
            for i in 0..nx {
                let x = col as f32 + (i as f32 + 0.5) / nx as f32;
                let y = row as f32 * 2.0 + (j as f32 + 0.5) * 2.0 / ny as f32;
                let c = at(x, y);
                any |= c.is_some();
                sub[j * nx + i] = c.unwrap_or((0, 0, 0));
            }
        }
        any
    });
    for (x, y) in left {
        empty(buf, x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_colours_are_kept_exactly() {
        let (a, b) = ((200, 10, 10), (10, 10, 200));
        let sub = [a, b, b, a, a, a, b, b];
        let (ch, fg, bg) = encode(Picture::Octant, &sub, &[1; 8]);
        assert_eq!((fg, bg), (a, b));
        assert_eq!(ch, OCTANTS[0b0011_1001]);
    }

    #[test]
    fn left_column_is_the_left_half_block() {
        let (a, b) = ((1, 2, 3), (200, 200, 200));
        assert_eq!(encode(Picture::Sextant, &[a, b, a, b, a, b], &[1; 6]).0, '▌');
        assert_eq!(encode(Picture::Quadrant, &[a, b, a, b], &[1; 4]).0, '▌');
    }

    #[test]
    fn a_heavy_pixel_keeps_its_colour() {
        // a lone barrel pixel among two ground shades survives when it weighs more
        let (g1, g2, barrel) = ((90, 120, 60), (100, 130, 70), (255, 230, 150));
        let sub = [g1, g2, g1, g2, barrel, g1];
        let (_, fg, bg) = encode(Picture::Sextant, &sub, &[1, 1, 1, 1, 6, 1]);
        assert!(fg == barrel || bg == barrel);
    }

    #[test]
    fn square_frames_resample_to_each_grid() {
        // a 1x1-cell area at scale 2: 2x4 square pixels, top half red, bottom blue
        let (r, b) = ((255, 0, 0), (0, 0, 255));
        let px = vec![r, r, r, r, b, b, b, b];
        for p in [Picture::Quadrant, Picture::Octant] {
            let mut buf = Buffer::empty(Rect::new(0, 0, 1, 1));
            blit_square(&mut buf, Rect::new(0, 0, 1, 1), &px, 2, p);
            assert_eq!(buf[(0, 0)].symbol(), "▀", "{p:?}");
        }
    }

    #[test]
    fn names_round_trip() {
        for p in ALL {
            assert_eq!(Picture::parse(p.name()), Some(p));
            assert_eq!(Picture::parse(p.label()), Some(p));
        }
    }
}
