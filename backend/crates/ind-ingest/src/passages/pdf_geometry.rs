//! Boxes for a passage of a PDF page, in the coordinates both readers draw in: fractions
//! of the page as displayed, which is its crop box clipped to its media box and turned by
//! its `/Rotate`, measured from the top left.
//!
//! Glyphs are read from the library's character extraction, which reports each one where
//! the content stream draws it, in unrotated page space with origin bottom left, along
//! with the matrix it was drawn with. Its line and word extraction cannot be used: it
//! turns some runs into the displayed frame and leaves others as drawn, by the page's
//! `/Rotate` and each run's own angle, and lays every run out as if it were horizontal.
//! Character extraction does not clip to what is visible, so glyphs drawn outside the
//! visible box are left out, as the page text leaves them out.
//!
//! Glyphs are grouped here into the lines they were drawn on, while the page text a quote
//! is found in follows reading order across columns. The two are tied together by their
//! letters and digits, which both hold in full: spaces, hyphens at line ends and
//! punctuation are where they differ.

use std::collections::BTreeMap;

use ind_application::passages::Found;
use ind_domain::PdfRect;
use pdf_oxide::document::PdfDocument;
use pdf_oxide::layout::TextChar;

/// How far a clipped side stays inside the far edges of the page: a coordinate parsed
/// back from JSON can land one unit in the last place above the sum it was made from,
/// and the stored position must stay within the page.
const EDGE_MARGIN: f64 = 1e-9;
/// The share of the font size a glyph's box rises above its baseline, the rest falling
/// below it: the web reader's text layer sizes its spans the same way for a font whose
/// metrics it does not know.
const ASCENT: f64 = 0.8;
/// How far, in font sizes, a glyph's baseline may lie from the first of its line, so that
/// a raised or lowered glyph such as a footnote mark stays on its line.
const BASELINE_DRIFT: f64 = 0.5;
/// The widest space, in font sizes, between two glyphs of one drawn line. Past it, glyphs
/// on one baseline belong to separate lines, such as the same line of two columns.
const LINE_GAP: f64 = 1.0;
/// How far a glyph's baseline, as a unit vector, may stray from a quarter turn for its box
/// to be trusted.
const SQUARE: f64 = 1e-3;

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

    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            bottom: self.bottom.min(other.bottom),
            right: self.right.max(other.right),
            top: self.top.max(other.top),
        }
    }

    fn holds(&self, (x, y): (f64, f64)) -> bool {
        (self.left..=self.right).contains(&x) && (self.bottom..=self.top).contains(&y)
    }
}

/// A glyph as drawn: the way its line runs, in whole degrees anticlockwise from the
/// page's x axis, and its origin measured along that way and across it.
struct Drawn {
    ch: char,
    angle: i32,
    along: f64,
    across: f64,
    size: f64,
    /// Its advance, when the library measures it truly: it measures along the page's x
    /// axis, which only an upright or upside-down glyph runs along.
    width: Option<f64>,
    /// Its baseline runs at a quarter turn and it is not mirrored, so a rectangle on the
    /// page holds it. A slant, as of a synthetic italic, leaves the baseline as it is.
    square: bool,
}

impl Drawn {
    fn of(glyph: &TextChar) -> Option<Self> {
        let [a, b, c, d, _, _] = glyph.get_matrix().map(f64::from);
        let (x, y) = (f64::from(glyph.origin_x), f64::from(glyph.origin_y));
        let size = f64::from(glyph.font_size);
        let (scale, rise) = (a.hypot(b), c.hypot(d));
        let usable = [x, y, size, scale, rise]
            .iter()
            .all(|value| value.is_finite())
            && size > 0.0
            && scale > 0.0
            && rise > 0.0;
        if !usable {
            return None;
        }
        let angle = (b.atan2(a).to_degrees().round() as i32).rem_euclid(360);
        let (dx, dy) = direction(angle);
        let square = angle % 90 == 0
            && (a / scale - dx).abs() < SQUARE
            && (b / scale - dy).abs() < SQUARE
            && a * d - b * c > 0.0;
        Some(Self {
            ch: glyph.char,
            angle,
            along: x * dx + y * dy,
            across: y * dx - x * dy,
            size,
            width: (square && angle % 180 == 0).then_some(f64::from(glyph.advance_width)),
            square,
        })
    }

    /// Its box `width` long, from a fifth of its size below the baseline to four fifths
    /// above, turned with it.
    fn area(&self, width: f64) -> Area {
        let (dx, dy) = direction(self.angle);
        let point = |along: f64, across: f64| (along * dx - across * dy, along * dy + across * dx);
        Area::around(
            point(self.along, self.across - (1.0 - ASCENT) * self.size),
            point(self.along + width, self.across + ASCENT * self.size),
        )
    }
}

/// The unit vector `angle` degrees anticlockwise from the x axis, exact at quarter turns.
fn direction(angle: i32) -> (f64, f64) {
    match angle {
        0 => (1.0, 0.0),
        90 => (0.0, 1.0),
        180 => (-1.0, 0.0),
        270 => (0.0, -1.0),
        _ => {
            let (sin, cos) = f64::from(angle).to_radians().sin_cos();
            (cos, sin)
        }
    }
}

/// The glyphs of one drawn line in the order they run, each with its box unless it is
/// drawn at an angle no box can follow, and the number of the baseline it is on.
struct Run {
    line: usize,
    glyphs: Vec<(char, Option<Area>)>,
}

/// The glyphs grouped into drawn lines: by the way they run, then by baseline, then split
/// where a gap along the baseline is too wide for one line.
fn runs(mut drawn: Vec<Drawn>) -> Vec<Run> {
    drawn.sort_by(|p, q| {
        p.angle
            .cmp(&q.angle)
            .then(q.across.total_cmp(&p.across))
            .then(p.along.total_cmp(&q.along))
    });
    let mut runs = Vec::new();
    let mut rest = drawn.as_mut_slice();
    let mut line = 0;
    while let Some(first) = rest.first() {
        let (angle, across, size) = (first.angle, first.across, first.size);
        let end = rest
            .iter()
            .position(|glyph| glyph.angle != angle || across - glyph.across > BASELINE_DRIFT * size)
            .unwrap_or(rest.len());
        let (band, after) = rest.split_at_mut(end);
        split_line(band, line, &mut runs);
        rest = after;
        line += 1;
    }
    runs
}

/// Splits the glyphs on one baseline into drawn lines.
fn split_line(band: &mut [Drawn], line: usize, runs: &mut Vec<Run>) {
    band.sort_by(|p, q| p.along.total_cmp(&q.along));
    // Only an upright or upside-down glyph's width is reported, so elsewhere a glyph is
    // taken to reach the next one, and the last one as far as glyphs here usually step.
    let mut steps: Vec<f64> = band
        .windows(2)
        .map(|pair| pair[1].along - pair[0].along)
        .filter(|step| *step > 0.0)
        .collect();
    steps.sort_by(f64::total_cmp);
    let usual = steps.get(steps.len() / 2).copied();
    let mut glyphs = Vec::new();
    for (at, glyph) in band.iter().enumerate() {
        let step = band.get(at + 1).map(|next| next.along - glyph.along);
        let reach = glyph.width.or(usual).unwrap_or(glyph.size / 2.0);
        let ends = step.is_none_or(|step| step - reach > LINE_GAP * glyph.size);
        let width = match (glyph.width, step) {
            (Some(width), _) => width,
            (None, Some(step)) if !ends => step,
            _ => reach,
        };
        glyphs.push((glyph.ch, glyph.square.then(|| glyph.area(width))));
        if ends {
            runs.push(Run {
                line,
                glyphs: std::mem::take(&mut glyphs),
            });
        }
    }
}

/// A letter or digit drawn on the page: the baseline it is on and its box, unless it is
/// drawn at an angle no box can follow.
#[derive(Clone, Copy)]
struct Glyph {
    line: usize,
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
        let chars = document.extract_chars(page).ok()?;
        let (left, bottom, right, top) = document.get_page_visible_box(page).ok()?;
        let view = Area {
            left: f64::from(left),
            bottom: f64::from(bottom),
            right: f64::from(right),
            top: f64::from(top),
        };
        if view.right <= view.left || view.top <= view.bottom {
            return None;
        }
        let rotation = document.get_page_rotation(page).unwrap_or(0);
        let visible = chars
            .iter()
            .filter(|glyph| view.holds((f64::from(glyph.origin_x), f64::from(glyph.origin_y))))
            .filter_map(Drawn::of)
            .collect();

        let letters = Letters::of(text);
        let mut glyphs = vec![None; letters.starts.len()];
        let mut claimed = BTreeMap::new();
        let mut drawn: Vec<Run> = runs(visible)
            .into_iter()
            .map(|run| Run {
                line: run.line,
                glyphs: run
                    .glyphs
                    .into_iter()
                    .filter(|(ch, _)| ch.is_alphanumeric())
                    .collect(),
            })
            .collect();
        // Longer lines claim their place in the text first, so a short line such as a
        // page number cannot take letters that belong to a line of prose.
        drawn.sort_by_key(|run| std::cmp::Reverse(run.glyphs.len()));
        for run in drawn {
            let wanted: String = run.glyphs.iter().map(|(ch, _)| *ch).collect();
            let Some(at) = letters.free_occurrence(&wanted, run.glyphs.len(), &claimed) else {
                continue;
            };
            claimed.insert(at, at + run.glyphs.len());
            for (offset, (_, area)) in run.glyphs.into_iter().enumerate() {
                if let Some(slot) = glyphs.get_mut(at + offset) {
                    *slot = Some(Glyph {
                        line: run.line,
                        area,
                    });
                }
            }
        }
        Some(Self {
            view,
            rotation,
            glyphs,
        })
    }

    /// The boxes of the passage at `found` in the page's `text`; `None` unless every
    /// letter and digit of it was matched to a glyph with a box.
    pub(super) fn boxes(&self, text: &str, found: &Found) -> Option<PassageBoxes> {
        let letters = |part: &str| part.chars().filter(|ch| ch.is_alphanumeric()).count();
        let first = letters(&text[..found.start]);
        let count = letters(&text[found.start..found.end]);
        if count == 0 {
            return None;
        }
        let mut lines: Vec<(usize, Area)> = Vec::new();
        for glyph in self.glyphs.get(first..first + count)? {
            let glyph = (*glyph)?;
            let area = glyph.area?;
            // Only the box just opened grows: the same baseline met again after another
            // line is the next column.
            match lines.last_mut() {
                Some((line, last)) if *line == glyph.line => *last = last.union(area),
                _ => lines.push((glyph.line, area)),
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

/// The letters and digits of a page's text, run together.
struct Letters {
    text: String,
    /// The byte offset in `text` of each letter.
    starts: Vec<usize>,
}

impl Letters {
    fn of(text: &str) -> Self {
        let text: String = text.chars().filter(|ch| ch.is_alphanumeric()).collect();
        let starts = text.char_indices().map(|(at, _)| at).collect();
        Self { text, starts }
    }

    /// The index of the first letter where `wanted`, `count` letters long, occurs over
    /// letters no other line has claimed. `claimed` maps each claimed run's first letter
    /// to the letter after its last.
    fn free_occurrence(
        &self,
        wanted: &str,
        count: usize,
        claimed: &BTreeMap<usize, usize>,
    ) -> Option<usize> {
        if count == 0 {
            return None;
        }
        let mut from = 0;
        loop {
            let byte = *self.starts.get(from)?;
            let found = byte + self.text.get(byte..)?.find(wanted)?;
            let at = self.starts.binary_search(&found).ok()?;
            match claimed.range(..at + count).next_back() {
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
