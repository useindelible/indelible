/// A line of 12 pt Helvetica whose baseline starts at `(x, baseline)` in page space,
/// origin bottom left, and runs `angle` degrees anticlockwise from the page's x axis.
pub struct PdfLine {
    pub text: String,
    pub x: f64,
    pub baseline: f64,
    pub angle: i32,
}

impl PdfLine {
    /// A line drawn along the page's x axis.
    pub fn new(text: impl Into<String>, x: f64, baseline: f64) -> Self {
        Self {
            text: text.into(),
            x,
            baseline,
            angle: 0,
        }
    }

    /// The same line drawn `angle` degrees anticlockwise about its start.
    pub fn turned(self, angle: i32) -> Self {
        Self { angle, ..self }
    }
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
    let mut objects = vec![
        String::new(),
        String::new(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_owned(),
    ];
    let mut kids = Vec::new();
    for page in pages {
        let mut content = String::new();
        for line in &page.lines {
            let text = line
                .text
                .replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)");
            // Rounded so that a quarter turn writes exact zeros, not the error in its cosine.
            let (sin, cos) = f64::from(line.angle).to_radians().sin_cos();
            let (sin, cos) = ((sin * 1e6).round() / 1e6, (cos * 1e6).round() / 1e6);
            content.push_str(&format!(
                "BT /F1 12 Tf {cos} {sin} {} {cos} {} {} Tm ({text}) Tj ET\n",
                -sin, line.x, line.baseline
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
             /Contents {contents} 0 R /Resources << /Font << /F1 3 0 R >> >> >>",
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
