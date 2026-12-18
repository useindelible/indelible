//! Boxes for a passage of a PDF page, in the coordinates both readers draw in: fractions
//! of the page as displayed, which is its crop box clipped to its media box and turned by
//! its `/Rotate`, measured from the top left.
//!
//! The library reports glyphs in unrotated page space, origin bottom left, as lines in
//! top-to-bottom order, while the page text a quote is found in follows reading order
//! across columns. The two are tied together by their letters and digits, which both
//! hold in full: spaces, hyphens at line ends and punctuation are where they differ.

use std::collections::BTreeMap;

use ind_application::passages::Found;
use ind_domain::PdfRect;
use pdf_oxide::document::PdfDocument;
use pdf_oxide::geometry::Rect;

/// How far a clipped side stays inside the far edges of the page: a coordinate parsed
/// back from JSON can land one unit in the last place above the sum it was made from,
/// and the stored position must stay within the page.
const EDGE_MARGIN: f64 = 1e-9;
/// The share of the font size a glyph's box rises above its baseline, the rest falling
/// below it: the web reader's text layer sizes its spans the same way for a font whose
/// metrics it does not know.
const ASCENT: f64 = 0.8;

/// A rectangle in unrotated page space, as corners.
#[derive(Clone, Copy)]
struct Area {
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

impl Area {
    fn of_glyph(rect: &Rect) -> Self {
        let baseline = f64::from(rect.y);
        let size = f64::from(rect.height);
        Self {
            left: f64::from(rect.x),
            right: f64::from(rect.x) + f64::from(rect.width),
            bottom: baseline - (1.0 - ASCENT) * size,
            top: baseline + ASCENT * size,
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
}

/// A letter or digit drawn on the page: the line it is on and its box.
#[derive(Clone, Copy)]
struct Glyph {
    line: usize,
    area: Area,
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
        let lines = document.extract_text_lines(page).ok()?;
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

        let letters = Letters::of(text);
        let mut glyphs = vec![None; letters.starts.len()];
        let mut claimed = BTreeMap::new();
        let mut drawn: Vec<(usize, Vec<(char, Area)>)> = lines
            .iter()
            .enumerate()
            .map(|(line, text_line)| {
                let glyphs = text_line
                    .words
                    .iter()
                    .flat_map(|word| {
                        let per_glyph = word.chars.len() == word.text.chars().count();
                        word.text.chars().enumerate().map(move |(at, ch)| {
                            let rect = match word.chars.get(at) {
                                Some(glyph) if per_glyph => &glyph.bbox,
                                _ => &word.bbox,
                            };
                            (ch, Area::of_glyph(rect))
                        })
                    })
                    .filter(|(ch, _)| ch.is_alphanumeric())
                    .collect();
                (line, glyphs)
            })
            .collect();
        // Longer lines claim their place in the text first, so a short line such as a
        // page number cannot take letters that belong to a line of prose.
        drawn.sort_by_key(|(_, glyphs)| std::cmp::Reverse(glyphs.len()));
        for (line, line_glyphs) in drawn {
            let wanted: String = line_glyphs.iter().map(|(ch, _)| *ch).collect();
            let Some(at) = letters.free_occurrence(&wanted, line_glyphs.len(), &claimed) else {
                continue;
            };
            claimed.insert(at, at + line_glyphs.len());
            for (offset, (_, area)) in line_glyphs.into_iter().enumerate() {
                if let Some(slot) = glyphs.get_mut(at + offset) {
                    *slot = Some(Glyph { line, area });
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
    /// letter and digit of it was matched to a glyph.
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
            match lines.iter_mut().find(|(line, _)| *line == glyph.line) {
                Some((_, area)) => *area = area.union(glyph.area),
                None => lines.push((glyph.line, glyph.area)),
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
