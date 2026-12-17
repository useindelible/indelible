/// A line of 12 pt Helvetica whose baseline starts at `(x, baseline)` in page space,
/// origin bottom left, and runs `angle` degrees anticlockwise from the page's x axis.
///
/// Its text is drawn in WinAnsi, except that `ﬁ` and `ﬂ` draw the font's ligature glyphs
/// and U+0301 draws its spacing acute, which `glyphs` says how to read.
pub struct PdfLine {
    pub text: String,
    pub x: f64,
    pub baseline: f64,
    pub angle: i32,
    pub glyphs: GlyphMap,
}

/// What a line's font tells a reader its ligature and accent glyphs stand for.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum GlyphMap {
    /// No ToUnicode map, so a reader goes by the glyph names `fi`, `fl` and `acute`.
    #[default]
    Names,
    /// A ToUnicode map giving each ligature as its letters and the acute as U+0301.
    Letters,
    /// A ToUnicode map giving each ligature as one ligature character.
    Ligatures,
    /// As `Letters`, but each ligature comes from a font of its own whose widths claim it
    /// three times as wide as it is, and the line is kerned back after it, as producers
    /// that subset ligatures apart and place every glyph themselves can leave it.
    Kerned,
}

impl GlyphMap {
    const ALL: [Self; 4] = [Self::Names, Self::Letters, Self::Ligatures, Self::Kerned];

    fn font(self) -> usize {
        match self {
            Self::Names => 1,
            Self::Letters => 2,
            Self::Ligatures => 3,
            Self::Kerned => 4,
        }
    }

    fn to_unicode(self) -> Option<&'static str> {
        match self {
            Self::Names => None,
            Self::Letters | Self::Kerned => Some("<81> <0301>\n<AE> <00660069>\n<AF> <0066006C>"),
            Self::Ligatures => Some("<81> <0301>\n<AE> <FB01>\n<AF> <FB02>"),
        }
    }
}

/// The font the ligatures of a `Kerned` line are drawn in.
const KERNED_LIGATURES: usize = 5;

impl PdfLine {
    /// A line drawn along the page's x axis.
    pub fn new(text: impl Into<String>, x: f64, baseline: f64) -> Self {
        Self {
            text: text.into(),
            x,
            baseline,
            angle: 0,
            glyphs: GlyphMap::Names,
        }
    }

    /// The same line drawn `angle` degrees anticlockwise about its start.
    pub fn turned(self, angle: i32) -> Self {
        Self { angle, ..self }
    }

    /// The same line in a font whose glyphs read as `glyphs` says.
    pub fn read_as(self, glyphs: GlyphMap) -> Self {
        Self { glyphs, ..self }
    }
}

/// `text` as the body of a `TJ` array of string literals in the line fonts' encoding.
fn encoded(text: &str, glyphs: GlyphMap) -> String {
    let ligature = |code: &str| match glyphs {
        GlyphMap::Kerned => format!(
            ")] TJ /F{KERNED_LIGATURES} 12 Tf [(\\{code}) 1000] TJ /F{} 12 Tf [(",
            glyphs.font()
        ),
        _ => format!("\\{code}"),
    };
    text.chars()
        .map(|ch| match ch {
            '\\' | '(' | ')' => format!("\\{ch}"),
            ' '..='~' => ch.to_string(),
            '\u{301}' => "\\201".to_owned(),
            '\u{fb01}' => ligature("256"),
            '\u{fb02}' => ligature("257"),
            _ => format!(
                "\\{:03o}",
                u8::try_from(u32::from(ch)).expect("a Latin-1 character")
            ),
        })
        .collect()
}

/// A ToUnicode map reading the line fonts' codes as Latin-1, apart from `special`.
fn to_unicode_map(special: &str) -> String {
    let map = format!(
        "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def /CMapType 2 def\n\
         1 begincodespacerange <00> <FF> endcodespacerange\n\
         3 beginbfrange\n<20> <7E> <0020>\n<A0> <AD> <00A0>\n<B0> <FF> <00B0>\nendbfrange\n\
         3 beginbfchar\n{special}\nendbfchar\n\
         endcmap CMapName currentdict /CMap defineresource pop end end\n"
    );
    format!("<< /Length {} >>\nstream\n{map}endstream", map.len())
}

/// A page of `width` by `height` points. `crop_box` is `[left, bottom, right, top]`.
pub struct PdfPage {
    pub width: f64,
    pub height: f64,
    pub crop_box: Option<[f64; 4]>,
    pub rotate: i32,
    pub lines: Vec<PdfLine>,
}

impl PdfPage {
    /// A US Letter page, upright and uncropped.
    pub fn letter(lines: Vec<PdfLine>) -> Self {
        Self {
            width: 612.0,
            height: 792.0,
            crop_box: None,
            rotate: 0,
            lines,
        }
    }
}

/// An uncompressed PDF whose text sits exactly where its pages say, so a test can tell
/// where a reader draws it. A page without lines has no text, like a scan.
pub fn build_pdf(pages: &[PdfPage]) -> Vec<u8> {
    let mut objects = vec![String::new(), String::new()];
    let mut fonts = Vec::new();
    let mut font = |objects: &mut Vec<String>, number: usize, glyphs: GlyphMap, widths: &str| {
        let to_unicode = glyphs.to_unicode().map(|special| {
            objects.push(to_unicode_map(special));
            format!(" /ToUnicode {} 0 R", objects.len())
        });
        objects.push(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << \
             /BaseEncoding /WinAnsiEncoding /Differences [129 /acute 174 /fi /fl] >>{widths}{} >>",
            to_unicode.unwrap_or_default()
        ));
        fonts.push(format!("/F{number} {} 0 R", objects.len()));
    };
    for glyphs in GlyphMap::ALL {
        font(&mut objects, glyphs.font(), glyphs, "");
    }
    let widths = " /FirstChar 174 /LastChar 175 /Widths [1500 1500]";
    font(&mut objects, KERNED_LIGATURES, GlyphMap::Kerned, widths);
    let fonts = fonts.join(" ");
    let mut kids = Vec::new();
    for page in pages {
        let mut content = String::new();
        for line in &page.lines {
            let text = encoded(&line.text, line.glyphs);
            // Rounded so that a quarter turn writes exact zeros, not the error in its cosine.
            let (sin, cos) = f64::from(line.angle).to_radians().sin_cos();
            let (sin, cos) = ((sin * 1e6).round() / 1e6, (cos * 1e6).round() / 1e6);
            content.push_str(&format!(
                "BT /F{} 12 Tf {cos} {sin} {} {cos} {} {} Tm [({text})] TJ ET\n",
                line.glyphs.font(),
                -sin,
                line.x,
                line.baseline
            ));
        }
        if page.lines.is_empty() {
            content.push_str("0 0 1 rg 72 72 200 200 re f\n");
        }
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}endstream",
            content.len()
        ));
        let contents = objects.len();
        let crop = page
            .crop_box
            .map(|[l, b, r, t]| format!(" /CropBox [{l} {b} {r} {t}]"))
            .unwrap_or_default();
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}]{crop} /Rotate {} \
             /Contents {contents} 0 R /Resources << /Font << {fonts} >> >> >>",
            page.width, page.height, page.rotate
        ));
        kids.push(format!("{} 0 R", objects.len()));
    }
    objects[0] = "<< /Type /Catalog /Pages 2 0 R >>".to_owned();
    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        pages.len()
    );

    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}
