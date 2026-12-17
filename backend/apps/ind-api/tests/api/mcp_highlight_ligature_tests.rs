use ind_test_support::{GlyphMap, PdfLine, PdfPage, build_pdf};

use super::mcp_support::{McpFixture, close_box, quote, upload};

/// How far Helvetica advances over `text` at 12 pt, from its font metrics.
fn advance(text: &str) -> f64 {
    let units: u32 = text
        .chars()
        .map(|ch| match ch {
            'f' | 't' | ' ' => 278,
            'i' | 'j' | 'l' => 222,
            'm' => 833,
            'r' => 333,
            'c' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' | '\u{fb01}' | '\u{fb02}' => 500,
            'w' => 722,
            _ => 556,
        })
        .sum();
    f64::from(units) * 12.0 / 1000.0
}

/// The box around `from` to `to` points along a line that starts 72 points in, on a
/// Letter page.
fn box_at(baseline: f64, (from, to): (f64, f64)) -> [f64; 4] {
    [
        (72.0 + from) / 612.0,
        (792.0 - baseline - 9.6) / 792.0,
        (to - from) / 612.0,
        12.0 / 792.0,
    ]
}

/// The extent along a line of `quote`, drawn after `before`.
fn span(before: &str, quote: &str) -> (f64, f64) {
    (advance(before), advance(before) + advance(quote))
}

#[tokio::test]
async fn quotes_on_lines_with_ligatures_and_accents_are_boxed() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let line = |text: &str, baseline, glyphs| PdfLine::new(text, 72.0, baseline).read_as(glyphs);
    let kerned = "kerned pro\u{fb01}le and \u{fb02}oor plan";
    let pdf = build_pdf(&[PdfPage::letter(vec![
        line(kerned, 700.0, GlyphMap::Kerned),
        line("single \u{fb01}sh here", 680.0, GlyphMap::Ligatures),
        line("composed caf\u{e9} cr\u{e8}me open", 660.0, GlyphMap::Names),
        line("decomposed cafe\u{301} open", 640.0, GlyphMap::Letters),
    ])]);
    let document = upload(&web, pdf, "ligatures.pdf", "application/pdf").await;
    let quotes = [
        ("profile", ""),
        ("kerned", ""),
        ("plan", ""),
        ("fish", ""),
        ("caf\u{e9} cr\u{e8}me", ""),
        ("decomposed caf\u{e9}", ""),
    ];
    let highlights = quote((&mcp, &web), &document, &quotes).await;
    let boxed = |snapshot: &str| {
        let locator = highlights
            .iter()
            .map(|highlight| &highlight["locator"])
            .find(|locator| locator["text_snapshot"] == snapshot)
            .unwrap();
        let rects = locator["rects"].as_array().unwrap();
        assert_eq!(rects.len(), 1, "{snapshot}: {rects:?}");
        rects[0].clone()
    };

    // The ligatures' letters are reported past the glyphs drawn after them, so the word
    // holding one is boxed whole, and the rest of its line by its own letters.
    close_box(
        &boxed("profile"),
        box_at(700.0, span("kerned ", "pro\u{fb01}le")),
        "word with a ligature",
    );
    let words = box_at(700.0, span("", "kerned"));
    close_box(&boxed("kerned"), words, "word before the ligature");
    let before_plan = "kerned pro\u{fb01}le and \u{fb02}oor ";
    let plan = box_at(700.0, span(before_plan, "plan"));
    close_box(&boxed("plan"), plan, "word after the ligatures");
    // One character stands for the ligature in the text and on the page, and the quote
    // spells out its letters.
    let fish = box_at(680.0, span("single ", "\u{fb01}sh"));
    close_box(&boxed("\u{fb01}sh"), fish, "word read with a ligature");
    let composed = box_at(660.0, span("composed ", "caf\u{e9} cr\u{e8}me"));
    close_box(&boxed("caf\u{e9} cr\u{e8}me"), composed, "composed accents");
    let decomposed = box_at(640.0, span("", "decomposed cafe"));
    close_box(
        &boxed("decomposed cafe\u{301}"),
        decomposed,
        "decomposed accent",
    );
}
