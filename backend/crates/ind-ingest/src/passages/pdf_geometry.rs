//! Boxes for a passage of a PDF page, in the coordinates both readers draw in: fractions
//! of the page as displayed, measured from the top left.
//!
//! The page text and the glyphs come from the same spans, but the text puts them in another
//! order, such as down a column or cell by cell, and spaces and hyphenates them its own way.
//! So the two are tied together by their letters and digits, a drawn line at a time.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ind_application::passages::Found;
use ind_domain::PdfRect;
use pdf_oxide::document::PdfDocument;
use pdf_oxide::layout::TextSpan;
use pdf_oxide::text::bidi::looks_rtl;
use unicode_normalization::UnicodeNormalization;

/// How far a clipped side stays inside the far edges of the page: a coordinate parsed
/// back from JSON can land one unit in the last place above the sum it was made from,
/// and the stored position must stay within the page.
const EDGE_MARGIN: f64 = 1e-9;
/// The share of the font size above the baseline, as in the web reader's text layer.
const ASCENT: f64 = 0.8;
/// How far apart, in font sizes, the baselines of one line may lie: a footnote mark's differs.
const BASELINE_DRIFT: f64 = 0.5;
/// The widest gap, in font sizes, within a line. Past it lies another column or cell.
const LINE_GAP: f64 = 1.0;
/// How far a baseline may stray from a quarter turn for a rectangle to hold its glyphs.
const SQUARE: f32 = 1e-3;

/// A rectangle in unrotated page space, as corners.
#[derive(Clone, Copy)]
struct Area {
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

impl Area {
    fn around((x0, y0): (f64, f64), (x1, y1): (f64, f64)) -> Self {
        Self {
            left: x0.min(x1),
            bottom: y0.min(y1),
            right: x0.max(x1),
            top: y0.max(y1),
        }
    }

    fn of_page((x0, y0, x1, y1): (f32, f32, f32, f32)) -> Self {
        Self::around((x0.into(), y0.into()), (x1.into(), y1.into()))
    }

    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            bottom: self.bottom.min(other.bottom),
            right: self.right.max(other.right),
            top: self.top.max(other.top),
        }
    }
}

/// A letter or digit drawn on the page. It has no box when drawn at an angle none can follow.
#[derive(Clone, Copy)]
struct Glyph {
    letter: char,
    baseline: usize,
    span: usize,
    area: Option<Area>,
}

/// The passage's boxes, one per line it covers, and the box around them all.
pub(super) struct PassageBoxes {
    pub(super) lines: Vec<PdfRect>,
    pub(super) bounds: PdfRect,
}

/// The glyphs of one page, tied to the letters and digits of its text in order.
pub(super) struct PageGeometry {
    view: Area,
    rotation: i32,
    glyphs: Vec<Option<Glyph>>,
}

impl PageGeometry {
    /// `None` when the page cannot be measured.
    pub(super) fn read(document: &PdfDocument, page: usize, text: &str) -> Option<Self> {
        let media = Area::of_page(document.get_page_media_box(page).ok()?);
        let view = Area::of_page(document.get_page_visible_box(page).ok()?);
        if view.right <= view.left || view.top <= view.bottom {
            return None;
        }
        let mut lines = drawn_lines(document, page, media)?;
        let mut letters = Letters::of(text);
        lines.sort_by_cached_key(|line| letters.turn(line));
        let mut apart: Vec<&[Glyph]> = lines
            .iter()
            .filter(|line| !letters.claim(line))
            .flat_map(|line| line.chunk_by(|a, b| a.span == b.span))
            .collect();
        apart.sort_by_cached_key(|span| letters.turn(span));
        for span in apart {
            letters.claim(span);
        }
        Some(Self {
            view,
            rotation: document.get_page_rotation(page).unwrap_or(0),
            glyphs: letters.glyphs,
        })
    }

    /// The boxes of the passage at `found` in the page's `text`; `None` unless every
    /// letter and digit of it was matched to a glyph with a box.
    pub(super) fn boxes(&self, text: &str, found: &Found) -> Option<PassageBoxes> {
        let letters = |part: &str| part.chars().flat_map(letters_of).count();
        let first = letters(&text[..found.start]);
        let count = letters(&text[found.start..found.end]);
        if count == 0 {
            return None;
        }
        let mut lines: Vec<(usize, Area)> = Vec::new();
        for glyph in self.glyphs.get(first..first + count)? {
            let glyph = (*glyph)?;
            let area = glyph.area?;
            // A baseline met again after another line is the next column's.
            match lines.last_mut() {
                Some((baseline, last)) if *baseline == glyph.baseline => *last = last.union(area),
                _ => lines.push((glyph.baseline, area)),
            }
        }
        let rects: Vec<PdfRect> = lines
            .into_iter()
            .filter_map(|(_, area)| clip(self.displayed(area)))
            .collect();
        let bounds = rects
            .iter()
            .map(|rect| (rect.x, rect.y, rect.x + rect.width, rect.y + rect.height))
            .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
            .and_then(|(left, top, right, bottom)| {
                clip(PdfRect {
                    x: left,
                    y: top,
                    width: right - left,
                    height: bottom - top,
                })
            })?;
        Some(PassageBoxes {
            lines: rects,
            bounds,
        })
    }

    /// `area` as fractions of the displayed page from its top left.
    fn displayed(&self, area: Area) -> PdfRect {
        let a = self.display_point(area.left, area.bottom);
        let b = self.display_point(area.right, area.top);
        let (left, top) = (a.0.min(b.0), a.1.min(b.1));
        PdfRect {
            x: left,
            y: top,
            width: a.0.max(b.0) - left,
            height: a.1.max(b.1) - top,
        }
    }

    fn display_point(&self, x: f64, y: f64) -> (f64, f64) {
        let view = self.view;
        let across = (x - view.left) / (view.right - view.left);
        let down = 1.0 - (y - view.bottom) / (view.top - view.bottom);
        match self.rotation.rem_euclid(360) {
            90 => (1.0 - down, across),
            180 => (1.0 - across, 1.0 - down),
            270 => (down, 1.0 - across),
            _ => (across, down),
        }
    }
}

/// The letters and digits of a page's text, run together, and the glyphs tied to them.
struct Letters {
    text: String,
    /// The byte offset in `text` of each letter.
    starts: Vec<usize>,
    /// Each claimed run's first letter, mapped to the letter after its last.
    claimed: BTreeMap<usize, usize>,
    glyphs: Vec<Option<Glyph>>,
}

impl Letters {
    fn of(text: &str) -> Self {
        let text: String = text.chars().flat_map(letters_of).collect();
        let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        Self {
            glyphs: vec![None; starts.len()],
            claimed: BTreeMap::new(),
            text,
            starts,
        }
    }

    /// The order glyphs claim their place in: those with only one first, then longer ones, so
    /// that a page number cannot take letters that belong to a line of prose.
    fn turn(&self, drawn: &[Glyph]) -> (bool, Reverse<usize>) {
        let wanted: String = drawn.iter().map(|glyph| glyph.letter).collect();
        let repeated = self.text.find(&wanted) != self.text.rfind(&wanted);
        (repeated, Reverse(drawn.len()))
    }

    /// Ties `drawn` to the first place its letters occur that no other glyphs have claimed.
    fn claim(&mut self, drawn: &[Glyph]) -> bool {
        let wanted: String = drawn.iter().map(|glyph| glyph.letter).collect();
        let Some(at) = self.free_occurrence(&wanted, drawn.len()) else {
            return false;
        };
        self.claimed.insert(at, at + drawn.len());
        for (slot, glyph) in self.glyphs[at..].iter_mut().zip(drawn) {
            *slot = Some(*glyph);
        }
        true
    }

    fn free_occurrence(&self, wanted: &str, count: usize) -> Option<usize> {
        if count == 0 {
            return None;
        }
        let mut from = 0;
        loop {
            let byte = *self.starts.get(from)?;
            let found = byte + self.text.get(byte..)?.find(wanted)?;
            let at = self.starts.binary_search(&found).ok()?;
            match self.claimed.range(..at + count).next_back() {
                // Any occurrence starting before a claimed run ends overlaps it.
                Some((_, &end)) if end > at => from = end,
                _ => return Some(at),
            }
        }
    }
}

/// The part of `rect` on the page, or `None` when nothing is left.
fn clip(rect: PdfRect) -> Option<PdfRect> {
    let left = rect.x.max(0.0);
    let top = rect.y.max(0.0);
    let right = (rect.x + rect.width).min(1.0 - EDGE_MARGIN);
    let bottom = (rect.y + rect.height).min(1.0 - EDGE_MARGIN);
    (right > left && bottom > top).then_some(PdfRect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

/// The letters and digits `ch` is compared as: a ligature counts as its letters.
fn letters_of(ch: char) -> impl Iterator<Item = char> {
    std::iter::once(ch)
        .nfkd()
        .filter(|letter| letter.is_alphanumeric())
}

/// The glyphs drawn on a page, line by line.
fn drawn_lines(document: &PdfDocument, page: usize, media: Area) -> Option<Vec<Vec<Glyph>>> {
    // Spans snap a slight slant to a quarter turn, which only the glyphs still show.
    let slanted: Vec<(f64, f64)> = document
        .extract_chars(page)
        .ok()?
        .iter()
        .filter(|glyph| {
            let [a, b, ..] = glyph.get_matrix().map(f32::abs);
            a.min(b) > SQUARE * a.max(b)
        })
        .map(|glyph| (glyph.origin_x.into(), glyph.origin_y.into()))
        .collect();

    let mut lines = vec![Vec::new()];
    let mut baselines: Vec<(f32, f64)> = Vec::new();
    let mut previous: Option<(usize, f64)> = None;
    for (index, mut span) in document.extract_spans(page).ok()?.into_iter().enumerate() {
        let (x, y) = to_page_space(&mut span, media);
        let size = f64::from(span.font_size);
        let width = f64::from(span.bbox.width);
        let (sin, cos) = f64::from(span.rotation_degrees).to_radians().sin_cos();
        let (along, across) = (x * cos + y * sin, y * cos - x * sin);
        let level = |at: &(f32, f64)| {
            at.0 == span.rotation_degrees && (at.1 - across).abs() <= BASELINE_DRIFT * size
        };
        let baseline = baselines.iter().position(level).unwrap_or_else(|| {
            baselines.push((span.rotation_degrees, across));
            baselines.len() - 1
        });
        let gap =
            |(last, end): (usize, f64)| last != baseline || (along - end).abs() > LINE_GAP * size;
        if previous.is_some_and(gap) {
            lines.push(Vec::new());
        }
        previous = Some((baseline, along + width));

        let slants = slanted
            .iter()
            .any(|at| (at.0 - x).abs() < 1.0 && (at.1 - y).abs() < 1.0);
        let direction = direction(&span).filter(|_| !slants);
        let line = lines.last_mut()?;
        for (ch, from, to) in extents(span) {
            let area = direction.map(|(dx, dy)| {
                let point = |along, up| (x + along * dx - up * dy, y + along * dy + up * dx);
                Area::around(point(from, (ASCENT - 1.0) * size), point(to, ASCENT * size))
            });
            line.extend(letters_of(ch).map(|letter| Glyph {
                letter,
                baseline,
                span: index,
                area,
            }));
        }
    }
    Some(lines)
}

/// Each character of a span with where it starts and ends along the span.
fn extents(mut span: TextSpan) -> Vec<(char, f64, f64)> {
    let width = f64::from(span.bbox.width);
    // Glyphs placed out of order are misread, and the widths alone then place them better.
    if !span.char_x_offsets.is_sorted() {
        span.char_x_offsets.clear();
    }
    let glyphs = span.to_chars();
    let advance: f64 = glyphs.iter().map(|glyph| f64::from(glyph.bbox.width)).sum();
    // Widths leave out the spacing between letters.
    let stretch = match width / advance {
        stretch if span.char_x_offsets.is_empty() && (0.5..2.0).contains(&stretch) => stretch,
        _ => 1.0,
    };
    glyphs
        .iter()
        .map(|glyph| {
            let from = f64::from(glyph.bbox.x - span.bbox.x) * stretch;
            let to = from + f64::from(glyph.bbox.width) * stretch;
            (glyph.char, from, to)
        })
        .collect()
}

/// Undoes the page rotation the library applies to some spans, and returns the span's start.
fn to_page_space(span: &mut TextSpan, media: Area) -> (f64, f64) {
    let bbox = &mut span.bbox;
    let near = (
        f64::from(bbox.x) - media.left,
        f64::from(bbox.y) - media.bottom,
    );
    let far = (
        near.0 + f64::from(bbox.width),
        near.1 + f64::from(bbox.height),
    );
    let turn = |(x, y): (f64, f64)| match span.page_rotation_applied {
        90 => (media.right - y, media.bottom + x),
        180 => (media.right - x, media.top - y),
        270 => (media.left + y, media.top - x),
        _ => (media.left + x, media.bottom + y),
    };
    let area = Area::around(turn(near), turn(far));
    bbox.x = area.left as f32;
    bbox.y = area.bottom as f32;
    bbox.width = (area.right - area.left) as f32;
    (area.left, area.bottom)
}

/// The way a span's glyphs run. `None` where the library's layout of them cannot be trusted.
fn direction(span: &TextSpan) -> Option<(f64, f64)> {
    if span.mirrored || span.wmode != 0 || looks_rtl(&span.text) {
        return None;
    }
    match (span.rotation_degrees as i32).rem_euclid(360) {
        0 => Some((1.0, 0.0)),
        90 => Some((0.0, 1.0)),
        180 => Some((-1.0, 0.0)),
        270 => Some((0.0, -1.0)),
        _ => None,
    }
}
