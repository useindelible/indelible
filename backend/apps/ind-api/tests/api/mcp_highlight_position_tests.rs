use ind_mcp_types::tool;
use ind_test_support::{AuthedClient, PdfLine, PdfPage, build_epub, build_pdf};
use reqwest::StatusCode;
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};

use super::common::assert_json_response;
use super::mcp_support::{McpFixture, reader_slice};

async fn upload(client: &AuthedClient<'_>, bytes: Vec<u8>, name: &str, mime: &str) -> String {
    let form = Form::new().part(
        "file",
        Part::bytes(bytes)
            .file_name(name.to_owned())
            .mime_str(mime)
            .unwrap(),
    );
    let uploaded = assert_json_response(
        client.post_multipart("/api/v1/library/uploads", form).await,
        StatusCode::OK,
    )
    .await;
    uploaded["document_id"].as_str().unwrap().to_owned()
}

/// Highlights each quote on the document, then lists what the document holds as the
/// reader receives it; every refusal must say `reason`.
async fn quote(
    (mcp, web): (&AuthedClient<'_>, &AuthedClient<'_>),
    document: &str,
    quotes: &[(&str, &str)],
) -> Vec<Value> {
    for (quote, reason) in quotes {
        let outcome = mcp
            .mcp_call(
                tool::CREATE_HIGHLIGHT,
                json!({"document": document, "quote": quote}),
            )
            .await;
        match outcome {
            Ok(created) if reason.is_empty() => assert_eq!(created["document_id"], *document),
            Ok(created) => panic!("{quote:?} was highlighted: {created}"),
            Err(error) => assert!(error.contains(reason), "{quote:?}: {error}"),
        }
    }
    let listed = assert_json_response(
        web.get(&format!("/api/v1/documents/{document}/highlights"))
            .await,
        StatusCode::OK,
    )
    .await;
    listed["highlights"].as_array().unwrap().clone()
}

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

fn close(actual: &Value, expected: f64, what: &str) {
    let actual = actual.as_f64().unwrap();
    assert!(
        (actual - expected).abs() < 0.002,
        "{what}: {actual} is not {expected}"
    );
}

#[tokio::test]
async fn a_quote_in_a_pdf_is_placed_on_its_page() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let line = |text, x, baseline| PdfLine { text, x, baseline };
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
