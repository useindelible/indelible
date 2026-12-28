use ind_test_support::{PdfLine, PdfPage, build_pdf};

use super::mcp_support::{McpFixture, close, close_box, quote, upload};

/// Where a box drawn in page space shows on a page cropped to `crop` and turned `rotate`
/// degrees clockwise, as fractions of it from its top left. A quarter turn takes a point
/// `(x, y)` from the top left of a `width` by `height` page to `(height - y, x)`.
fn shown(crop: [f64; 4], rotate: i32, corners: [(f64, f64); 2]) -> [f64; 4] {
    let [left, bottom, right, top] = crop;
    let mut size = (right - left, top - bottom);
    let mut points = corners.map(|(x, y)| (x - left, top - y));
    for _ in 0..rotate / 90 {
        points = points.map(|(x, y)| (size.1 - y, x));
        size = (size.1, size.0);
    }
    let [(x0, y0), (x1, y1)] = points;
    let (width, height) = ((x1 - x0).abs(), (y1 - y0).abs());
    [
        x0.min(x1) / size.0,
        y0.min(y1) / size.1,
        width / size.0,
        height / size.1,
    ]
}

/// The corners of the box around a 12 pt line that starts at `start` and runs `angle`
/// degrees anticlockwise, `from` and `to` points along it, from a fifth of the font size
/// below its baseline to four fifths above.
fn line_box(start: (f64, f64), angle: i32, (from, to): (f64, f64)) -> [(f64, f64); 2] {
    let (sin, cos) = f64::from(angle).to_radians().sin_cos();
    let at = |along: f64, up: f64| {
        (
            start.0 + along * cos - up * sin,
            start.1 + along * sin + up * cos,
        )
    };
    [at(from, -2.4), at(to, 9.6)]
}

/// Words whose every letter Helvetica draws 556/1000 of the font size wide.
const WORDS: [&str; 16] = [
    "bad", "bag", "bed", "beg", "bud", "bun", "dab", "dog", "dug", "hen", "hob", "hog", "hub",
    "hug", "nod", "pod",
];
/// One of those words at 12 pt.
const WORD: f64 = 3.0 * 556.0 * 12.0 / 1000.0;
/// A Helvetica space at 12 pt.
const SPACE: f64 = 278.0 * 12.0 / 1000.0;

#[tokio::test]
async fn a_quote_is_boxed_where_it_shows_however_its_page_and_line_are_turned() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let crop = [20.0, 30.0, 600.0, 780.0];
    let turns: Vec<(i32, i32)> = [0, 90, 180, 270]
        .into_iter()
        .flat_map(|page| [0, 90, 180, 270].map(|line| (page, line)))
        .collect();
    let mut pages: Vec<PdfPage> = turns
        .iter()
        .zip(WORDS)
        .map(|(&(rotate, angle), word)| PdfPage {
            rotate,
            crop_box: Some(crop),
            ..PdfPage::letter(vec![
                PdfLine::new(format!("{word} egg end"), 300.0, 400.0).turned(angle),
            ])
        })
        .collect();
    // The first line is cropped away, and the page text holds only the second.
    pages.push(PdfPage {
        crop_box: Some(crop),
        ..PdfPage::letter(vec![
            PdfLine::new("Hidden words", 300.0, 785.0),
            PdfLine::new("Hidden words", 72.0, 100.0),
        ])
    });
    pages.push(PdfPage::letter(vec![
        PdfLine::new("Slanted words", 300.0, 400.0).turned(45),
        PdfLine::new("Leaning words", 72.0, 600.0).turned(3),
    ]));
    let document = upload(&web, build_pdf(&pages), "turns.pdf", "application/pdf").await;

    let quotes: Vec<String> = WORDS.iter().map(|word| format!("{word} egg")).collect();
    let mut asked: Vec<(&str, &str)> = quotes.iter().map(|quote| (quote.as_str(), "")).collect();
    asked.extend([
        ("Hidden words", ""),
        ("Slanted words", "could not be worked out"),
        ("Leaning words", "could not be worked out"),
    ]);
    let highlights = quote((&mcp, &web), &document, &asked).await;
    assert_eq!(highlights.len(), 17, "{highlights:?}");
    let on_page = |page: usize| {
        highlights
            .iter()
            .map(|highlight| &highlight["locator"])
            .find(|locator| locator["page"] == page as i64)
            .unwrap()
    };
    for (index, &(rotate, angle)) in turns.iter().enumerate() {
        let rects = on_page(index + 1)["rects"].as_array().unwrap();
        assert_eq!(rects.len(), 1, "{rects:?}");
        let quoted = line_box((300.0, 400.0), angle, (0.0, 2.0 * WORD + SPACE));
        let what = format!("page turned {rotate}, line turned {angle}");
        close_box(&rects[0], shown(crop, rotate, quoted), &what);
    }
    let hidden = &on_page(17)["rects"][0];
    close(&hidden["x"], (72.0 - 20.0) / 580.0, "visible line start");
    close(&hidden["y"], (780.0 - 109.6) / 750.0, "visible line top");
}

#[tokio::test]
async fn lines_on_upside_down_and_landscape_pages_are_boxed_one_by_one() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let line = |text, x, baseline, angle| PdfLine::new(text, x, baseline).turned(angle);
    let pdf = build_pdf(&[
        // Turned half round with its lines drawn upside down, so that it reads upright.
        PdfPage {
            rotate: 180,
            ..PdfPage::letter(vec![
                line("dog bed hen", 540.0, 100.0, 180),
                line("pod hub nod", 540.0, 114.0, 180),
            ])
        },
        // Landscape: a portrait page turned a quarter clockwise, its two columns drawn
        // running up the page.
        PdfPage {
            rotate: 90,
            ..PdfPage::letter(vec![
                line("bad bag bed", 100.0, 72.0, 90),
                line("dab dog dug", 100.0, 420.0, 90),
                line("beg bud bun", 114.0, 72.0, 90),
                line("hen hob hog", 114.0, 420.0, 90),
            ])
        },
    ]);
    let document = upload(&web, pdf, "turned.pdf", "application/pdf").await;
    let quotes = [("hen pod", ""), ("bag bed", ""), ("hob hog", "")];
    let highlights = quote((&mcp, &web), &document, &quotes).await;
    let boxed = |snapshot: &str| {
        let locator = highlights
            .iter()
            .map(|highlight| &highlight["locator"])
            .find(|locator| {
                let words: Vec<&str> = locator["text_snapshot"]
                    .as_str()
                    .unwrap()
                    .split_whitespace()
                    .collect();
                words.join(" ") == snapshot
            })
            .unwrap();
        locator["rects"].as_array().unwrap().clone()
    };
    let letter = [0.0, 0.0, 612.0, 792.0];
    let last_two_words = (WORD + SPACE, 3.0 * WORD + 2.0 * SPACE);

    let across = boxed("hen pod");
    assert_eq!(across.len(), 2, "{across:?}");
    let last_word = (2.0 * (WORD + SPACE), 3.0 * WORD + 2.0 * SPACE);
    let hen = line_box((540.0, 100.0), 180, last_word);
    close_box(
        &across[0],
        shown(letter, 180, hen),
        "upside down, first line",
    );
    let pod = line_box((540.0, 114.0), 180, (0.0, WORD));
    close_box(
        &across[1],
        shown(letter, 180, pod),
        "upside down, second line",
    );

    let left = line_box((100.0, 72.0), 90, last_two_words);
    close_box(&boxed("bag bed")[0], shown(letter, 90, left), "left column");
    let right = line_box((114.0, 420.0), 90, last_two_words);
    close_box(
        &boxed("hob hog")[0],
        shown(letter, 90, right),
        "right column",
    );
}
