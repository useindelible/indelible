use super::opf::looks_like_isbn;
use super::paths::normalize_path;
use super::text::count_words;
use super::toc::parse_nav_html;
use super::*;
use std::io::Write;

enum Spine<'a> {
    Listed(&'a str, &'a str),
    Unlisted(&'a str),
    Image,
}

fn create_epub_with_chapters(title: &str, author: &str, chapters: &[(&str, &str)]) -> Vec<u8> {
    let items: Vec<Spine> = chapters.iter().map(|(t, b)| Spine::Listed(t, b)).collect();
    create_epub(title, author, &items)
}

fn create_epub(title: &str, author: &str, items: &[Spine]) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let cursor = Cursor::new(&mut buf);
        let mut zip = zip::ZipWriter::new(cursor);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);

        zip.start_file("mimetype", options).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();

        zip.start_file("META-INF/container.xml", options).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?>
<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
        )
        .unwrap();

        let mut manifest_items = String::new();
        let mut spine_items = String::new();
        let mut ncx_points = String::new();

        for (i, item) in items.iter().enumerate() {
            manifest_items.push_str(&match item {
                Spine::Image => format!(r#"    <item id="ch{i}" href="ch{i}.png" media-type="image/png"/>"#),
                _ => format!(r#"    <item id="ch{i}" href="ch{i}.xhtml" media-type="application/xhtml+xml"/>"#),
            });
            manifest_items.push('\n');
            spine_items.push_str(&format!(r#"    <itemref idref="ch{i}"/>"#));
            spine_items.push('\n');
            if let Spine::Listed(ch_title, _) = item {
                ncx_points.push_str(&format!(
                    r#"    <navPoint id="navpoint-{i}"><navLabel><text>{ch_title}</text></navLabel><content src="ch{i}.xhtml"/></navPoint>"#
                ));
                ncx_points.push('\n');
            }
        }

        let opf = format!(
            r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>{title}</dc:title>
    <dc:creator>{author}</dc:creator>
    <dc:publisher>Test Publisher</dc:publisher>
    <dc:language>en</dc:language>
    <dc:identifier opf:scheme="ISBN">978-0-123456-78-9</dc:identifier>
  </metadata>
  <manifest>
{manifest_items}    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
  </manifest>
  <spine toc="ncx">
{spine_items}  </spine>
</package>"#
        );
        zip.start_file("OEBPS/content.opf", options).unwrap();
        zip.write_all(opf.as_bytes()).unwrap();

        let ncx = format!(
            r#"<?xml version="1.0"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/">
  <navMap>
{ncx_points}  </navMap>
</ncx>"#
        );
        zip.start_file("OEBPS/toc.ncx", options).unwrap();
        zip.write_all(ncx.as_bytes()).unwrap();

        for (i, item) in items.iter().enumerate() {
            let body = match item {
                Spine::Listed(_, body) | Spine::Unlisted(body) => body,
                Spine::Image => {
                    zip.start_file(format!("OEBPS/ch{i}.png"), options).unwrap();
                    zip.write_all(b"png").unwrap();
                    continue;
                }
            };
            let xhtml = format!(
                r#"<?xml version="1.0"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>Chapter</title><style>body {{ color: red; }}</style></head>
<body>
<h1>Chapter {}</h1>
<p>{body}</p>
</body>
</html>"#,
                i + 1
            );
            zip.start_file(format!("OEBPS/ch{i}.xhtml"), options)
                .unwrap();
            zip.write_all(xhtml.as_bytes()).unwrap();
        }

        zip.finish().unwrap();
    }
    buf
}

#[test]
fn process_minimal_epub() {
    let chapters = &[
        (
            "Introduction",
            "This is the introduction with some words to count for page estimation.",
        ),
        (
            "Chapter One",
            "The first chapter has more content. It discusses many topics in great detail over several paragraphs.",
        ),
    ];
    let data = create_epub_with_chapters("Test Book", "Test Author", chapters);
    let result = process_epub(&data).unwrap();

    assert_eq!(result.metadata.title.as_deref(), Some("Test Book"));
    assert_eq!(result.metadata.author.as_deref(), Some("Test Author"));
    assert_eq!(result.metadata.publisher.as_deref(), Some("Test Publisher"));
    assert_eq!(result.metadata.language.as_deref(), Some("en"));
    assert_eq!(result.metadata.isbn.as_deref(), Some("978-0-123456-78-9"));
    assert_eq!(result.metadata.total_chapters, 2);
    assert!(result.metadata.total_words > 0);

    assert_eq!(result.chapters.len(), 2);
    assert_eq!(result.toc.len(), 2);
    assert_eq!(result.toc[0].start_page, 1);
}

#[test]
fn entity_and_cdata_text_survives_metadata_toc_and_chapter_html() {
    let chapters = &[(
        "Part &amp; Parcel&#160;<![CDATA[<One>]]>",
        "Cats &amp; mice &#8212; <![CDATA[a <chase> & more]]> word&nbsp;word&mdash;it&rsquo;s",
    )];
    let data = create_epub_with_chapters(
        "Tom &amp; Jerry&#8217;s <![CDATA[<Tales>]]>",
        "Hanna &#38; Barbera &unknown;Studio",
        chapters,
    );
    let result = process_epub(&data).unwrap();

    assert_eq!(
        result.metadata.title.as_deref(),
        Some("Tom & Jerry\u{2019}s <Tales>")
    );
    assert_eq!(
        result.metadata.author.as_deref(),
        Some("Hanna & Barbera Studio")
    );
    assert_eq!(result.toc[0].title, "Part & Parcel\u{a0}<One>");
    assert!(
        result.chapters[0]
            .html
            .contains("<p>Cats &amp; mice \u{2014} a &lt;chase&gt; &amp; more word\u{a0}word\u{2014}it\u{2019}s</p>"),
        "{}",
        result.chapters[0].html
    );
}

#[test]
fn nav_document_labels_keep_entity_and_cdata_text() {
    let nav = r#"<html xmlns:epub="http://www.idpf.org/2007/ops"><body>
<nav epub:type="toc"><ol>
<li><a href="ch1.xhtml">Tom &amp; Jerry&#8217;s <![CDATA[<Start>]]></a></li>
</ol></nav></body></html>"#;
    let points = parse_nav_html(nav);

    assert_eq!(points.len(), 1);
    assert_eq!(points[0].label, "Tom & Jerry\u{2019}s <Start>");
    assert_eq!(points[0].content_src, "ch1.xhtml");
}

#[test]
fn chapter_list_names_every_stored_chapter_with_its_href_and_title() {
    let items = [
        Spine::Listed("One", "First chapter."),
        Spine::Image,
        Spine::Unlisted("A chapter the navigation leaves out."),
        Spine::Listed("Three", "Third chapter."),
    ];
    let result = process_epub(&create_epub("Test", "Author", &items)).unwrap();

    let stored = |spine_index: usize, href: &str, title: &str| EpubStoredChapter {
        spine_index,
        href: href.to_string(),
        title: title.to_string(),
    };
    assert_eq!(
        result.metadata.chapters,
        Some(vec![
            stored(0, "ch0.xhtml", "One"),
            stored(2, "ch2.xhtml", ""),
            stored(3, "ch3.xhtml", "Three"),
        ])
    );
    assert_eq!(result.metadata.total_chapters, 3);
}

#[test]
fn sanitizes_script_and_style_tags() {
    let chapters = &[(
        "Test",
        r#"<script>alert('xss')</script>Clean text<style>.bad{}</style>"#,
    )];
    let data = create_epub_with_chapters("Test", "Author", chapters);
    let result = process_epub(&data).unwrap();

    let html = &result.chapters[0].html;
    assert!(!html.contains("<script"));
    assert!(!html.contains("<style"));
    assert!(html.contains("Clean text"));
}

#[test]
fn page_estimation_consistency() {
    let long_text = "word ".repeat(1000);
    let chapters = &[
        ("Chapter 1", long_text.as_str()),
        ("Chapter 2", long_text.as_str()),
    ];
    let data = create_epub_with_chapters("Test", "Author", chapters);
    let result = process_epub(&data).unwrap();

    assert_eq!(result.toc[0].start_page, 1);
    let ch1_pages = result.toc[0].word_count / WORDS_PER_PAGE;
    assert!(result.toc[1].start_page > ch1_pages);

    let total_from_words = result.metadata.total_words.div_ceil(WORDS_PER_PAGE);
    assert_eq!(result.metadata.estimated_pages, total_from_words);
}

#[test]
fn invalid_zip_returns_error() {
    let result = process_epub(b"not a zip file");
    assert!(result.is_err());
}

#[test]
fn isbn_detection() {
    assert!(looks_like_isbn("978-0-123456-78-9"));
    assert!(looks_like_isbn("0123456789"));
    assert!(looks_like_isbn("012345678X"));
    assert!(!looks_like_isbn("abc"));
    assert!(!looks_like_isbn("12345"));
}

#[test]
fn normalize_path_handles_relative() {
    assert_eq!(normalize_path("OEBPS/../images/foo.png"), "images/foo.png");
    assert_eq!(normalize_path("OEBPS/./ch1.xhtml"), "OEBPS/ch1.xhtml");
    assert_eq!(normalize_path("a/b/c"), "a/b/c");
}

#[test]
fn count_words_strips_tags() {
    assert!(count_words("<h1>Title</h1><p>Some body text here</p>") >= 5);
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in files {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn attribute_references_find_archive_entries_and_never_unlock_a_scheme() {
    let opf = br#"<package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata/>
<manifest><item id="c1" href="text/tom&amp;jerry.xhtml" media-type="application/xhtml+xml"/>
<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest>
<spine toc="ncx"><itemref idref="c1"/></spine></package>"#;
    let ncx = br#"<ncx><navMap><navPoint id="n1"><navLabel><text>Start</text></navLabel>
<content src="text/tom&amp;jerry.xhtml#top"/></navPoint></navMap></ncx>"#;
    let chapter = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body>
<img src="../images/cat&amp;mouse.png" alt="Cat&nbsp;&amp; mouse"/>
<a href="?a=1&amp;b=2">query</a>
<a href="&#106;avascript:alert(1)">1</a>
<a href="java&#9;script:alert(1)">2</a>
<a href="&#1;javascript:alert(1)">3</a>
<a href="data&colon;text/html,x">4</a>
<a href="data:image/svg&#43;xml,x">5</a>
</body></html>"#;
    let data = zip_of(&[
        (
            "META-INF/container.xml",
            br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
        ),
        ("OEBPS/content.opf", opf),
        ("OEBPS/toc.ncx", ncx),
        ("OEBPS/text/tom&jerry.xhtml", chapter),
        ("OEBPS/images/cat&mouse.png", b"png"),
    ]);

    let result = process_epub(&data).unwrap();

    assert_eq!(result.chapters.len(), 1);
    assert_eq!(result.toc.len(), 1);
    assert_eq!(result.toc[0].title, "Start");
    let html = &result.chapters[0].html;
    assert!(
        html.contains("<img src=\"data:image/png;base64,cG5n\" alt=\"Cat\u{a0}&amp; mouse\" />"),
        "{html}"
    );
    assert!(
        html.contains(r#"<a href="?a=1&amp;b=2">query</a>"#),
        "{html}"
    );
    for label in 1..=5 {
        assert!(html.contains(&format!("<a>{label}</a>")), "{html}");
    }
}
