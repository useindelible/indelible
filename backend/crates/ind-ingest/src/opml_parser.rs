use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};

use ind_application::ports::{OpmlParseError, OpmlParser};

pub struct QuickXmlOpmlParser;

impl QuickXmlOpmlParser {
    pub fn new() -> Self {
        Self
    }
}

impl Default for QuickXmlOpmlParser {
    fn default() -> Self {
        Self::new()
    }
}

impl OpmlParser for QuickXmlOpmlParser {
    fn parse_feed_urls(&self, opml_xml: &str) -> Result<Vec<String>, OpmlParseError> {
        let mut reader = Reader::from_str(opml_xml);
        let mut urls = Vec::new();

        loop {
            match reader.read_event() {
                Ok(Event::Empty(ref e)) | Ok(Event::Start(ref e)) => {
                    if e.local_name().as_ref() == "outline" {
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == "xmlUrl"
                                && let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0)
                            {
                                let url = val.trim().to_string();
                                if !url.is_empty() {
                                    urls.push(url);
                                }
                            }
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(OpmlParseError::Invalid(e.to_string())),
                _ => {}
            }
        }

        Ok(urls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_urls_resolve_entity_and_character_references() {
        let opml = r#"<?xml version="1.0"?>
<opml version="2.0"><body>
  <outline text="Tom &amp; Jerry" xmlUrl="https://example.com/feed?a=1&amp;b=2"/>
  <outline text="Group"><outline xmlUrl=" https://example.com/&#126;ada/rss "></outline></outline>
  <outline text="Folder only"/>
</body></opml>"#;

        let urls = QuickXmlOpmlParser::new().parse_feed_urls(opml).unwrap();

        assert_eq!(
            urls,
            [
                "https://example.com/feed?a=1&b=2",
                "https://example.com/~ada/rss"
            ]
        );
    }
}
