use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::BytesRef;

pub(super) fn local_name(name: &str) -> &str {
    name.split_once(':').map_or(name, |(_, local)| local)
}

/// The reader reports `&amp;` and `&#38;` as their own events between the
/// surrounding text, so text collectors must append them explicitly. Only the
/// five predefined XML entities have a meaning without a DTD; any other named
/// reference is dropped rather than failing the whole run of text.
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
