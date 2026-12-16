use std::borrow::Cow;

use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::BytesRef;
use quick_xml::events::attributes::Attribute;

pub(super) fn local_name(name: &str) -> &str {
    name.split_once(':').map_or(name, |(_, local)| local)
}

/// The reader reports `&amp;` and `&#38;` as their own events between the
/// surrounding text, so text collectors must append them explicitly. EPUB
/// chapters are XHTML written by HTML tools, so named references resolve
/// against the HTML5 entity set (`&nbsp;`, `&mdash;`), as a browser would; a
/// name outside it is dropped rather than failing the whole run of text.
pub(super) fn push_reference(out: &mut String, reference: &BytesRef<'_>) {
    match reference.resolve_char_ref() {
        Ok(Some(ch)) => out.push(ch),
        Ok(None) => {
            if let Some(text) = resolve_predefined_entity(reference) {
                out.push_str(text);
            }
        }
        Err(_) => {}
    }
}

/// An attribute value with its references resolved, HTML5 named entities
/// included. A value holding a reference that cannot be resolved yields
/// `None`, so callers skip it rather than use the still-escaped text as a path
/// or URL.
pub(super) fn attr_value(attr: &Attribute<'_>) -> Option<String> {
    attr.normalized_value(XmlVersion::Implicit1_0)
        .ok()
        .map(Cow::into_owned)
}
