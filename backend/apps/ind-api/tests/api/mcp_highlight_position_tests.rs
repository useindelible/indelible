use ind_mcp_types::tool;
use ind_test_support::{PdfLine, PdfPage, build_epub, build_pdf};
use reqwest::StatusCode;
use serde_json::json;

use super::common::assert_json_response;
use super::mcp_support::{McpFixture, close, quote, reader_slice, upload};

#[tokio::test]
async fn a_quote_in_a_book_is_placed_in_its_chapter() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let book = build_epub(
        "Rules",
        &[
            ("One", "Ownership has <em>one</em> rule."),
            ("Two", "Borrowing &mdash; it ends here."),
            ("Three", "It ends here too."),
        ],
    );
    let document = upload(&web, book, "rules.epub", "application/epub+zip").await;

    let highlights = quote(
        (&mcp, &web),
        &document,
        &[
            ("Borrowing - it ends", ""),
            ("ends here", "occurs 2 times"),
            (
                "one rule. Two Borrowing",
                "runs from one chapter into the next",
            ),
            ("no such rule", "not in the document"),
        ],
    )
    .await;
    assert_eq!(highlights.len(), 1, "a refused quote stores nothing");
    let locator = &highlights[0]["locator"];
    assert_eq!(locator["type"], "epub");

    let contents = assert_json_response(
        web.get(&format!("/api/v1/documents/{document}/epub/toc"))
            .await,
        StatusCode::OK,
    )
    .await;
    let second = contents["toc"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["spine_index"] == 1)
        .unwrap();
    assert_eq!(locator["chapter"], second["id"]);
    let chapter = web
        .get(&format!("/api/v1/documents/{document}/epub/chapters/1"))
        .await
        .text()
        .await
        .unwrap();
    assert_eq!(
        reader_slice(&chapter, &locator["start_offset"], &locator["end_offset"]),
        "Borrowing \u{2014} it ends"
    );
}

#[tokio::test]
async fn a_quote_in_a_pdf_is_placed_on_its_page() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let line = PdfLine::new;
    let left = [
        "The first column begins",
        "with a sentence that ques-",
        "tions every line of",
        "prose before it ends here.",
        "A second paragraph opens",
        "in the same column and",
        "keeps going a while more.",
    ];
    let right = [
        "Meanwhile the right column",
        "tells another story that",
        "should be read only after",
        "the left column is done.",
        "It too has a second part",
        "that spans a few lines",
        "until the page is over.",
    ];
    let columns = (0..left.len())
        .flat_map(|row| {
            let baseline = 700.0 - row as f64 * 14.0;
            [
                line(left[row], 72.0, baseline),
                line(right[row], 320.0, baseline),
            ]
        })
        .collect();
    let pdf = build_pdf(&[
        PdfPage::letter(vec![
            line("The quick brown fox", 72.0, 720.0),
            line("jumps over the lazy dog", 72.0, 700.0),
        ]),
        PdfPage {
            rotate: 90,
            ..PdfPage::letter(vec![line("Turned page words", 72.0, 720.0)])
        },
        PdfPage {
            crop_box: Some([50.0, 100.0, 562.0, 692.0]),
            ..PdfPage::letter(vec![line("Cropped page words", 100.0, 600.0)])
        },
        PdfPage::letter(columns),
    ]);
    let document = upload(&web, pdf, "pages.pdf", "application/pdf").await;

    let highlights = quote(
        (&mcp, &web),
        &document,
        &[
            ("brown fox jumps", ""),
            ("Turned page", ""),
            ("Cropped page", ""),
            ("brown fox\njumps", ""),
            ("a sentence that questions every line", ""),
            ("words", "occurs 2 times"),
            ("lazy dog Turned", "runs from one page into the next"),
        ],
    )
    .await;
    assert_eq!(highlights.len(), 4, "{highlights:?}");
    let on_page = |page: i64| {
        highlights
            .iter()
            .map(|highlight| &highlight["locator"])
            .find(|locator| locator["page"] == page)
            .unwrap()
    };

    // Fractions of the page as displayed, from its top left. A line's box runs from a
    // fifth of the font size below its baseline to four fifths above.
    let lines = on_page(1)["rects"].as_array().unwrap();
    assert_eq!(lines.len(), 2, "{lines:?}");
    close(&lines[0]["y"], (792.0 - 729.6) / 792.0, "first line top");
    close(&lines[0]["height"], 12.0 / 792.0, "line height");
    assert!(
        lines[0]["x"].as_f64().unwrap() > 100.0 / 612.0,
        "brown is not first"
    );
    close(&lines[1]["x"], 72.0 / 612.0, "second line start");
    close(&lines[1]["y"], (792.0 - 709.6) / 792.0, "second line top");
    close(&on_page(1)["y"], (792.0 - 729.6) / 792.0, "box top");

    // Turned a quarter clockwise, the page shows its top left corner at the top right,
    // with the line running down the page.
    let turned = &on_page(2)["rects"][0];
    close(&turned["x"], 717.6 / 792.0, "turned line left");
    close(&turned["width"], 12.0 / 792.0, "turned line thickness");
    close(&turned["y"], 72.0 / 612.0, "turned line start");

    let cropped = &on_page(3)["rects"][0];
    close(&cropped["x"], 50.0 / 512.0, "cropped line start");
    close(&cropped["y"], (692.0 - 609.6) / 592.0, "cropped line top");
    close(&cropped["height"], 12.0 / 592.0, "cropped line height");

    // The page's text reads down the left column before the right one, and joins the
    // word hyphenated across its lines; the boxes stay in the left column.
    let column = on_page(4)["rects"].as_array().unwrap();
    assert_eq!(column.len(), 2, "{column:?}");
    assert!(column[0]["x"].as_f64().unwrap() > 72.0 / 612.0);
    close(&column[1]["x"], 72.0 / 612.0, "continued line start");
    close(
        &column[1]["y"],
        (792.0 - 681.6) / 792.0,
        "continued line top",
    );
    assert!(
        column
            .iter()
            .all(|rect| rect["x"].as_f64().unwrap() + rect["width"].as_f64().unwrap() < 0.5),
        "{column:?}"
    );

    let in_reader = assert_json_response(
        web.post_json(
            &format!("/api/v1/documents/{document}/highlights"),
            &json!({"color": "green", "text_content": "ques-\ntions every",
                "locator": {"type": "pdf", "page": 4, "x": 0.1, "y": 0.1, "width": 0.3,
                    "height": 0.04, "text_snapshot": "ques-\ntions every"}}),
        )
        .await,
        StatusCode::CREATED,
    )
    .await;
    let quoted = mcp
        .mcp_call(
            tool::CREATE_HIGHLIGHT,
            json!({"document": document, "quote": "questions every"}),
        )
        .await
        .unwrap();
    assert_eq!(quoted["highlight_id"], in_reader["id"]);

    let scan = upload(
        &web,
        build_pdf(&[PdfPage::letter(vec![])]),
        "scan.pdf",
        "application/pdf",
    )
    .await;
    let none = quote((&mcp, &web), &scan, &[("anything", "no readable text")]).await;
    assert!(none.is_empty());
}

#[tokio::test]
async fn a_quote_over_blocks_is_stored_with_their_breaks() {
    const CHORES: &str = "<html><body><ul><li>Nets are checked by hand.</li>\
        <li>Hulls are scraped and painted.</li></ul><p>Ropes are coiled<br>and stowed.</p>\
        </body></html>";
    let fixture = McpFixture::new().await;
    let saved = fixture.readable_document("Chores", CHORES).await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let mut ids = Vec::new();
    for quote in ["by hand. Hulls are", "coiled and", "by hand.\nHulls are"] {
        let created = mcp
            .mcp_call(
                tool::CREATE_HIGHLIGHT,
                json!({"document": saved.document_id, "quote": quote}),
            )
            .await
            .unwrap();
        ids.push((created["highlight_id"].clone(), created["created"].clone()));
    }
    assert_eq!(ids[2], (ids[0].0.clone(), json!(false)));

    let stored = assert_json_response(
        fixture
            .web_client()
            .get(&format!(
                "/api/v1/documents/{}/highlights",
                saved.document_id
            ))
            .await,
        StatusCode::OK,
    )
    .await;
    let mut texts: Vec<_> = stored["highlights"]
        .as_array()
        .unwrap()
        .iter()
        .map(|highlight| highlight["text_content"].as_str().unwrap().to_owned())
        .collect();
    texts.sort();
    assert_eq!(texts, ["by hand.\nHulls are", "coiled\nand"]);
}

#[tokio::test]
async fn a_quote_stays_in_its_column_where_the_gutter_is_narrow() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let left = [
        "Boats are pulled up the shore each",
        "autumn before the first storm comes",
        "in, and the crews scrape every hull",
        "clean of weed while the wood is wet.",
        "Two coats of tar go on the planks",
        "and one on the keel, which wears the",
        "fastest where it drags over stones.",
    ];
    let right = [
        "Nets are mended through the winter",
        "in the long sheds behind the harbour",
        "wall, by lamp light when days close",
        "in. A good net lasts for ten seasons",
        "if it is dried after every landing,",
        "and far less when it is left in salt",
        "water heaped on the deck overnight.",
    ];
    // The library lays these spans out row by row, while the text reads down each column.
    let mut lines = vec![PdfLine::new(
        "Work on the shore from autumn until the boats go out again in spring",
        72.0,
        730.0,
    )];
    for (row, (left, right)) in left.into_iter().zip(right).enumerate() {
        let baseline = 700.0 - row as f64 * 14.0;
        lines.push(PdfLine::new(left, 72.0, baseline));
        lines.push(PdfLine::new(right, 286.0, baseline));
    }
    let pdf = build_pdf(&[PdfPage::letter(lines)]);
    let document = upload(&web, pdf, "columns.pdf", "application/pdf").await;
    let quotes = [("first storm comes in, and the crews", "")];
    let highlights = quote((&mcp, &web), &document, &quotes).await;

    let rects = highlights[0]["locator"]["rects"].as_array().unwrap();
    assert_eq!(rects.len(), 2, "{rects:?}");
    let right_edge =
        |rect: &serde_json::Value| rect["x"].as_f64().unwrap() + rect["width"].as_f64().unwrap();
    assert!(rects[0]["x"].as_f64().unwrap() > 72.0 / 612.0);
    close(&rects[0]["y"], (792.0 - 695.6) / 792.0, "first line top");
    close(&rects[1]["x"], 72.0 / 612.0, "second line start");
    close(&rects[1]["y"], (792.0 - 681.6) / 792.0, "second line top");
    assert!(
        rects.iter().all(|rect| right_edge(rect) < 286.0 / 612.0),
        "{rects:?}"
    );
}
