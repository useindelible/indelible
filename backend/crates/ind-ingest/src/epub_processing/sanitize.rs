use std::io::Cursor;

use base64::Engine;
use quick_xml::events::Event;
use quick_xml::reader::Reader;
use zip::ZipArchive;

use super::io::read_zip_bytes;
use super::paths::resolve_path_from_chapter;
use super::xml::{local_name, push_reference};
use crate::archive_limits::ArchiveReadBudget;

const ALLOWED_TAGS: &[&str] = &[
    "p",
    "br",
    "hr",
    "div",
    "span",
    "section",
    "article",
    "aside",
    "header",
    "footer",
    "nav",
    "main",
    "figure",
    "figcaption",
    "details",
    "summary",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "a",
    "em",
    "strong",
    "b",
    "i",
    "u",
    "s",
    "sub",
    "sup",
    "small",
    "mark",
    "abbr",
    "cite",
    "code",
    "kbd",
    "samp",
    "var",
    "time",
    "dfn",
    "q",
    "blockquote",
    "pre",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "th",
    "td",
    "caption",
    "colgroup",
    "col",
    "img",
    "picture",
    "source",
    "math",
    "ruby",
    "rt",
    "rp",
];

fn is_allowed_tag(local: &str) -> bool {
    ALLOWED_TAGS.iter().any(|t| t.eq_ignore_ascii_case(local))
}

/// Attributes preserved on allowed tags. `style` is deliberately excluded:
/// inline CSS enables overlay/clickjacking tricks, `url()` tracking fetches, and
/// legacy script vectors, and the reader applies its own typography regardless.
fn is_allowed_attr(key: &str) -> bool {
    matches!(
        key,
        "class"
            | "id"
            | "name"
            | "lang"
            | "dir"
            | "role"
            | "aria-label"
            | "alt"
            | "title"
            | "href"
            | "src"
            | "colspan"
            | "rowspan"
    )
}

/// Largest image inlined as a `data:` URI. Bounds the DOM bloat any single
/// image (e.g. an oversized SVG) can add to a chapter, below the whole-archive
/// decompression budget. Larger images are dropped rather than embedded.
const INLINE_IMAGE_MAX_BYTES: usize = 8 * 1024 * 1024;

pub(super) fn sanitize_chapter_html(
    html: &str,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    opf_dir: &str,
    chapter_href: &str,
    budget: &mut ArchiveReadBudget,
) -> String {
    let chapter_dir = chapter_href
        .rfind('/')
        .map(|i| &chapter_href[..i + 1])
        .unwrap_or("");

    let mut result = String::with_capacity(html.len());
    let mut reader = Reader::from_str(html);
    reader.config_mut().check_end_names = false;
    let mut buf = Vec::new();
    let mut skip_depth: u32 = 0;
    let mut in_body = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                if local == "body" {
                    in_body = true;
                } else if skip_depth > 0 {
                    skip_depth += 1;
                } else if local == "script"
                    || local == "style"
                    || local == "iframe"
                    || local == "object"
                    || local == "embed"
                    || local == "form"
                    || local == "input"
                    || local == "textarea"
                    || local == "button"
                    || local == "select"
                    || local == "link"
                    || local == "svg"
                {
                    // svg can carry active content (scripts, foreignObject, event
                    // handlers, use/animate); drop the whole subtree.
                    skip_depth = 1;
                } else if in_body && is_allowed_tag(local) {
                    result.push('<');
                    result.push_str(local);

                    for attr in e.attributes().flatten() {
                        let raw_key = attr.key.as_ref().to_string();
                        // Normalize xml:id to id so fragment anchors work
                        let key = if raw_key == "xml:id" {
                            "id".to_string()
                        } else {
                            raw_key
                        };
                        let val = attr.value;

                        if (key == "src" || key == "xlink:href")
                            && let Some(data_uri) = resolve_image_as_data_uri(
                                archive,
                                opf_dir,
                                chapter_dir,
                                &val,
                                budget,
                            )
                        {
                            result.push(' ');
                            result.push_str(&key);
                            result.push_str("=\"");
                            result.push_str(&data_uri);
                            result.push('"');
                            continue;
                        }

                        let is_url_attr = key == "href" || key == "src";
                        if is_allowed_attr(&key) && (!is_url_attr || is_safe_uri(&val, &key)) {
                            result.push(' ');
                            result.push_str(&key);
                            result.push_str("=\"");
                            result.push_str(&escape_attr(&val));
                            result.push('"');
                        }
                    }
                    result.push('>');
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                if local == "body" {
                    in_body = false;
                } else if skip_depth > 0 {
                    skip_depth -= 1;
                } else if in_body && is_allowed_tag(local) {
                    result.push_str("</");
                    result.push_str(local);
                    result.push('>');
                }
            }
            Ok(Event::Empty(ref e)) => {
                if skip_depth > 0 || !in_body {
                    // skip
                } else {
                    let name = e.name();
                    let local = local_name(name.as_ref());
                    if !is_allowed_tag(local) {
                        // skip disallowed self-closing tags
                    } else {
                        result.push('<');
                        result.push_str(local);

                        for attr in e.attributes().flatten() {
                            let key = attr.key.as_ref().to_string();
                            let val = attr.value;

                            if (key == "src" || key == "xlink:href")
                                && let Some(data_uri) = resolve_image_as_data_uri(
                                    archive,
                                    opf_dir,
                                    chapter_dir,
                                    &val,
                                    budget,
                                )
                            {
                                result.push(' ');
                                result.push_str(&key);
                                result.push_str("=\"");
                                result.push_str(&data_uri);
                                result.push('"');
                                continue;
                            }

                            let is_url_attr = key == "href" || key == "src";
                            if is_allowed_attr(&key) && (!is_url_attr || is_safe_uri(&val, &key)) {
                                result.push(' ');
                                result.push_str(&key);
                                result.push_str("=\"");
                                result.push_str(&escape_attr(&val));
                                result.push('"');
                            }
                        }
                        result.push_str(" />");
                    }
                }
            }
            Ok(Event::Text(ref e)) if skip_depth == 0 && in_body => {
                result.push_str(&escape_html(&e.xml10_content()));
            }
            Ok(Event::CData(ref e)) if skip_depth == 0 && in_body => {
                result.push_str(&escape_html(&e.xml10_content()));
            }
            Ok(Event::GeneralRef(ref e)) if skip_depth == 0 && in_body => {
                let mut text = String::new();
                push_reference(&mut text, e);
                result.push_str(&escape_html(&text));
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    result
}

fn resolve_image_as_data_uri(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    opf_dir: &str,
    chapter_dir: &str,
    href: &str,
    budget: &mut ArchiveReadBudget,
) -> Option<String> {
    if href.starts_with("data:") || href.starts_with("http://") || href.starts_with("https://") {
        return None;
    }

    let resolved = resolve_path_from_chapter(opf_dir, chapter_dir, href);
    // Do not inline SVG: it is the one raster-image format that can carry active
    // content. Dropping the src (returning None) is safer than embedding an
    // unsanitized image/svg+xml data URI.
    if resolved.to_ascii_lowercase().ends_with(".svg") {
        return None;
    }
    let bytes = read_zip_bytes(archive, &resolved, budget)?;
    if bytes.len() > INLINE_IMAGE_MAX_BYTES {
        return None;
    }

    let mime = guess_image_mime(&resolved);
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{};base64,{}", mime, encoded))
}
fn guess_image_mime(path: &str) -> &'static str {
    let lower = path.to_lowercase();
    if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_attr(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn is_safe_uri(val: &str, attr_name: &str) -> bool {
    let trimmed = val.trim().to_lowercase();
    if trimmed.is_empty() {
        return true;
    }
    // Block dangerous URI schemes.
    if trimmed.starts_with("javascript:")
        || trimmed.starts_with("vbscript:")
        || trimmed.starts_with("data:text/html")
    {
        return false;
    }
    // Never let SVG through a url attribute: inline `<svg>` is dropped by the tag
    // allowlist and `.svg` files are not inlined, but an SVG could still be
    // referenced directly via `data:image/svg+xml` or a `.svg`/`.svgz` URL. SVG
    // is the one image format that can carry active content, so reject it here
    // (the attribute is then dropped rather than preserved).
    if trimmed.starts_with("data:image/svg") || url_path_has_svg_extension(&trimmed) {
        return false;
    }
    // For src attributes (which auto-load resources), block remote URLs.
    // Images are already inlined as data: URIs during processing;
    // any remaining http(s) src values are off-origin resource loads.
    if attr_name == "src" && (trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return false;
    }
    true
}

fn url_path_has_svg_extension(trimmed_lower: &str) -> bool {
    let path = trimmed_lower
        .split(['?', '#'])
        .next()
        .unwrap_or(trimmed_lower);
    path.ends_with(".svg") || path.ends_with(".svgz")
}
