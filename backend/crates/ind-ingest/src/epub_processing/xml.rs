use std::borrow::Cow;

use quick_xml::XmlVersion;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::BytesRef;
use quick_xml::events::attributes::Attribute;

pub(super) fn local_name(name: &str) -> &str {
    name.split_once(':').map_or(name, |(_, local)| local)
}

/// The reader reports references as events of their own, between the surrounding text. EPUBs
/// use HTML5 names (`&nbsp;`); an unknown one is dropped rather than failing the whole text.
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

/// `None` when a reference cannot be resolved, so escaped text never serves as a path or URL.
pub(super) fn attr_value(attr: &Attribute<'_>) -> Option<String> {
    attr.normalized_value(XmlVersion::Implicit1_0)
        .ok()
        .map(Cow::into_owned)
}
