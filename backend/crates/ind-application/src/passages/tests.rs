use std::time::{Duration, Instant};

use ind_domain::HighlightLocator;
use ind_html::{ReaderText, reader_text};
use serde::Deserialize;

use super::*;

fn plain(text: &str) -> ReaderText {
    ReaderText {
        text: text.to_owned(),
        breaks: Vec::new(),
        cells: Vec::new(),
    }
}

fn found(text: &ReaderText, quote: &str) -> String {
    match ReadableText::new(std::slice::from_ref(text)).find(&plain(quote), None) {
        Located::Once(found) => text.text[found.start..found.end].to_owned(),
        Located::Repeated(count) => format!("{count} times"),
        Located::Missing => "missing".into(),
        Located::Straddles => "straddles".into(),
    }
}

#[test]
fn a_quote_is_found_by_its_words_whatever_its_spacing() {
    let owners =
        plain("Each value has one owner. It\u{2019}s dropped \u{2014} once.\nEach value moves.");
    let places = plain("It was nowhere; now here it is.");
    let marked = reader_text("<p>a foo<b>bar</b> b</p><p>next</p>");
    for (text, quote, expected) in [
        (&owners, "one owner .", "one owner."),
        (&owners, "one  owner", "one owner"),
        (
            &owners,
            "It's dropped - once.",
            "It\u{2019}s dropped \u{2014} once.",
        ),
        (
            &owners,
            "owner.It\u{2019}s\n dropped",
            "owner. It\u{2019}s dropped",
        ),
        (&owners, "Each value", "2 times"),
        (&owners, "Eachvalue", "missing"),
        (&owners, "two owners", "missing"),
        (&owners, "  ", "missing"),
        (&places, "now here", "now here"),
        (&places, "nowhere", "nowhere"),
        (&places, "nowhere;now", "nowhere; now"),
        (&plain("go nowhere"), "now here", "missing"),
        (&plain("go now here"), "nowhere", "missing"),
        (&marked, "foobar b", "foobar b"),
        (&marked, "foo bar", "missing"),
        (&marked, "b next", "bnext"),
        (&marked, "bnext", "missing"),
        (&plain("soft\u{ad}ware"), "software", "soft\u{ad}ware"),
        (&plain("caf\u{e9} au lait"), "caf\u{e9}au", "missing"),
        (&plain("aaa"), "aa", "2 times"),
    ] {
        assert_eq!(found(text, quote), expected, "{quote:?} in {:?}", text.text);
    }
}

#[test]
fn a_letter_matches_however_either_side_stores_it_and_other_letters_do_not() {
    let marks = format!("a{} b", "\u{301}".repeat(200));
    let parted = ReaderText {
        text: "cafe\u{301}x".into(),
        breaks: vec![4],
        cells: Vec::new(),
    };
    for (text, quote, expected) in [
        (&plain("a \u{fb01}sh dish"), "fish", "\u{fb01}sh"),
        (&plain("go fish now"), "\u{fb01}sh", "fish"),
        (&plain("a \u{fb01}sh"), "ish", "\u{fb01}sh"),
        (&plain("a \u{fb01}sh"), "fis", "\u{fb01}s"),
        (&plain("o\u{fb00} on"), "f", "\u{fb00}"),
        (&plain("o\u{fb03}ce"), "office", "o\u{fb03}ce"),
        (&plain("le cafe\u{301} noir"), "caf\u{e9}", "cafe\u{301}"),
        (&plain("le caf\u{e9} noir"), "cafe\u{301}", "caf\u{e9}"),
        (&plain("le cafe\u{301} noir"), "cafe", "missing"),
        (&plain("le caf\u{e9} noir"), "cafe", "missing"),
        (&plain("my r\u{e9}sum\u{e9}"), "resume", "missing"),
        (&plain("10\u{b2} km"), "102", "missing"),
        (&plain("q\u{301}x"), "q", "missing"),
        (&plain("q\u{301}x"), "q\u{301}", "q\u{301}"),
        (&plain(&marks), &marks, &marks),
        (&plain(&marks), "a", "missing"),
        (&plain("\u{301}abc def"), "abc", "abc"),
        (&plain("\u{301}abc def"), "\u{301}abc", "\u{301}abc"),
        (
            &plain("cafe\u{ad}\u{301} noir"),
            "caf\u{e9}",
            "cafe\u{ad}\u{301}",
        ),
        (&parted, "caf\u{e9}", "missing"),
        (&parted, "cafe", "cafe"),
    ] {
        assert_eq!(found(text, quote), expected, "{quote:?} in {:?}", text.text);
    }
}

#[test]
fn spellings_of_one_passage_compare_alike_and_other_words_do_not() {
    for (one, other, alike) in [
        ("one owner.", "one owner .", true),
        ("It's\n now", "It\u{2019}s now", true),
        ("nowhere", "now here", false),
        ("now here", "now there", false),
        ("a \u{fb01}sh", "a fish", true),
        ("caf\u{e9}", "cafe\u{301}", true),
        ("caf\u{e9}", "cafe", false),
        ("10\u{b2}", "102", false),
    ] {
        assert_eq!(comparable(one) == comparable(other), alike, "{one:?}");
    }
}

#[test]
fn sections_part_words_and_hold_an_occurrence_whole() {
    let pages = [plain("The first page ends"), plain("here. The second page")];
    let text = ReadableText::new(&pages);
    assert_eq!(text.find(&plain("ends here"), None), Located::Straddles);
    assert_eq!(text.find(&plain("endshere"), None), Located::Missing);
    assert_eq!(text.find(&plain("page"), None), Located::Repeated(2));
    let Located::Once(second) = text.find(&plain("second"), None) else {
        panic!("second is on one page");
    };
    assert_eq!((second.section, second.start, second.end), (1, 10, 16));
}

#[test]
fn context_tells_occurrences_apart() {
    let text = ReadableText::new(&[plain("Alpha target. Beta target. Gamma target.")]);
    let context = |prefix: &str, suffix: &str| QuoteContext {
        prefix: Some(prefix.into()),
        suffix: Some(suffix.into()),
    };
    let Located::Once(found) = text.find(&plain("target"), Some(&context("Beta ", ". Gamma")))
    else {
        panic!("context picks the second target");
    };
    assert_eq!(found.start, "Alpha target. Beta ".len());
    assert_eq!(
        text.find(&plain("target"), Some(&context("Delta", ""))),
        Located::Repeated(3)
    );
    assert_eq!(text.find(&plain("target"), None), Located::Repeated(3));
}

/// A text of one repeated letter is the worst case for a search that checks every
/// occurrence from its start: this one would take minutes that way.
#[test]
fn searching_is_linear_in_the_text() {
    let text = ReadableText::new(&[plain(&"a".repeat(1_000_000))]);
    let quote = plain(&"a".repeat(10_000));
    let started = Instant::now();
    assert_eq!(text.find(&quote, None), Located::Repeated(990_001));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_highlight_marks_the_passage_where_it_covers_the_same_place() {
    let epub = |chapter: &str, start, end| HighlightLocator::Epub {
        chapter: chapter.into(),
        start_offset: start,
        end_offset: end,
    };
    let pdf = |page, x| HighlightLocator::Pdf {
        page,
        x,
        y: 0.1,
        width: 0.4,
        height: 0.02,
        text_snapshot: "words".into(),
        rects: None,
    };
    let placed = |locator| QuotePlacement {
        text: "words".into(),
        prefix: String::new(),
        suffix: String::new(),
        locator,
        reach: Some((9, 16)),
    };
    let in_chapter = placed(epub("ch1", 10, 15));
    for (other, same) in [
        (epub("ch1", 10, 15), true),
        (epub("ch1", 9, 16), true),
        (epub("ch1", 8, 15), false),
        (epub("ch1", 10, 14), false),
        (epub("ch2", 10, 15), false),
    ] {
        assert_eq!(in_chapter.marks_same_passage(&other), same, "{other:?}");
    }
    let on_page = placed(pdf(2, 0.2));
    assert!(on_page.marks_same_passage(&pdf(2, 0.25)));
    assert!(!on_page.marks_same_passage(&pdf(2, 0.45)));
    assert!(!on_page.marks_same_passage(&pdf(3, 0.2)));
    assert!(!on_page.marks_same_passage(&epub("ch1", 10, 15)));
}

#[derive(Deserialize)]
struct Case {
    name: String,
    html: String,
    text: String,
    passages: Vec<Passage>,
}

#[derive(Deserialize)]
struct Passage {
    quote: String,
    start: usize,
    end: usize,
    /// The text a selection of the passage reads, which a highlight of it stores.
    stored: String,
}

/// The same cases run through the web reader's own sanitiser and text index, so the
/// offsets found here are the offsets the reader draws at.
#[test]
fn offsets_agree_with_the_reader() {
    let cases: Vec<Case> = serde_json::from_str(include_str!(
        "../../../../../shared/fixtures/reader-text.json"
    ))
    .unwrap();
    for case in cases {
        let reader = reader_text(&case.html);
        assert_eq!(reader.text, case.text, "{}", case.name);
        let text = ReadableText::new(std::slice::from_ref(&reader));
        for passage in case.passages {
            for quote in [&passage.quote, &passage.stored] {
                let Located::Once(found) = text.find(&plain(quote), None) else {
                    panic!("{}: {quote:?} not found once", case.name);
                };
                assert_eq!(
                    (found.start_utf16, found.end_utf16),
                    (passage.start, passage.end),
                    "{}: {quote:?}",
                    case.name,
                );
                assert_eq!(
                    reader.selected(found.start, found.end),
                    passage.stored,
                    "{}",
                    case.name
                );
            }
        }
    }
}

#[test]
fn a_stored_range_holds_a_quote_only_where_its_words_fill_it() {
    let chapters = [
        plain("Intro."),
        plain("Each value \u{2014} it has one owner. Each value moves. A \u{fb01}sh cafe\u{301}."),
    ];
    let text = ReadableText::new(&chapters);
    let utf16 = |at: &str| {
        let byte = chapters[1].text.find(at).unwrap();
        chapters[1].text[..byte].encode_utf16().count()
    };
    let range = |from: &str, to: &str| (utf16(from), utf16(to) + to.encode_utf16().count());
    let passage = "it has one owner.";
    for (section, bounds, quote, held) in [
        (1, range("it has", "owner."), passage, Some(passage)),
        (
            1,
            range("it has", "owner."),
            "it has  one\nowner .",
            Some(passage),
        ),
        (
            1,
            (utf16("it has") - 1, utf16("one") - 1),
            "it has",
            Some("it has"),
        ),
        (1, range("it has", "owner"), passage, None),
        (1, range("t has", "owner."), passage, None),
        (1, range("Each", "moves."), "Each value moves.", None),
        (0, range("it has", "owner."), passage, None),
        (2, (0, 3), "Each", None),
        (
            1,
            range("\u{fb01}sh", "\u{fb01}sh"),
            "fish",
            Some("\u{fb01}sh"),
        ),
        (
            1,
            range("cafe", "cafe\u{301}"),
            "caf\u{e9}",
            Some("cafe\u{301}"),
        ),
        (1, range("cafe", "cafe"), "cafe", None),
    ] {
        let at = text
            .holds_at(section, bounds, &plain(quote))
            .map(|found| &chapters[found.section].text[found.start..found.end]);
        assert_eq!(at, held, "{quote:?} at {section}:{bounds:?}");
    }
}
