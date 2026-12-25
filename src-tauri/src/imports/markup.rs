//! A small reader for HTML and XML: enough for copied web pages and playlist
//! files, which only need tags, attributes and text.

pub enum Piece<'a> {
    /// A tag's name and its attributes.
    Open(&'a str, &'a str),
    Close(&'a str),
    Text(&'a str),
}

pub struct Pieces<'a>(&'a str);

pub fn pieces(text: &str) -> Pieces<'_> {
    Pieces(text)
}

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        loop {
            let text = self.0;
            if text.is_empty() {
                return None;
            }
            if !text.starts_with('<') {
                let end = text.find('<').unwrap_or(text.len());
                self.0 = &text[end..];
                return Some(Piece::Text(&text[..end]));
            }
            if text.starts_with("<!--") {
                self.0 = text.find("-->").map_or("", |end| &text[end + 3..]);
                continue;
            }
            let end = tag_end(text);
            let inside = text[1..end].trim_end_matches('/');
            self.0 = text.get(end + 1..).unwrap_or("");
            if inside.starts_with(['!', '?']) {
                continue;
            }
            if let Some(name) = inside.strip_prefix('/') {
                return Some(Piece::Close(name.trim()));
            }
            let split = inside.find(|c: char| c.is_ascii_whitespace()).unwrap_or(inside.len());
            return Some(Piece::Open(&inside[..split], &inside[split..]));
        }
    }
}

/// Where a tag ends. A ">" inside quotes does not end it.
fn tag_end(text: &str) -> usize {
    let mut quote = None;
    for (at, c) in text.char_indices().skip(1) {
        match (quote, c) {
            (None, '>') => return at,
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), c) if c == open => quote = None,
            _ => {}
        }
    }
    text.len()
}

/// The value of an attribute.
pub fn attribute(attributes: &str, name: &str) -> Option<String> {
    let mut rest = attributes.trim_start();
    while !rest.is_empty() {
        let end = rest.find(|c: char| c == '=' || c.is_ascii_whitespace()).unwrap_or(rest.len());
        let key = &rest[..end];
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
            let (start, stop) = match quote {
                Some(quote) => (1, after[1..].find(quote).map_or(after.len(), |i| i + 1)),
                None => {
                    (0, after.find(|c: char| c.is_ascii_whitespace()).unwrap_or(after.len()))
                }
            };
            value = &after[start..stop];
            rest = after.get(stop + start..).unwrap_or("").trim_start();
        } else if end == 0 {
            // Something that is no attribute at all.
            break;
        }
        if key.eq_ignore_ascii_case(name) {
            return Some(decode(value));
        }
    }
    None
}

/// Turns `&amp;` and the like back into characters.
pub fn decode(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        result.push_str(&rest[..at]);
        rest = &rest[at..];
        let known = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let c = match &rest[1..end] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                name => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end + 1))
        });
        let (c, length) = known.unwrap_or(('&', 1));
        result.push(c);
        rest = &rest[length..];
    }
    result.push_str(rest);
    result
}

/// Text as people see it: entities decoded, spaces and line breaks joined.
pub fn visible(text: &str) -> String {
    decode(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_attributes_and_text_are_told_apart() {
        let html = r#"<!-- <a href="no"> --><A class=x data-n="a > b" href='/s?a=1&amp;b=2'>Tom &amp; J&#39;s<br/> <b>x</b></A>"#;
        let mut open = vec![];
        let mut text = String::new();
        for piece in pieces(html) {
            match piece {
                Piece::Open(name, attributes) => open.push((name, attribute(attributes, "href"))),
                Piece::Text(t) => text.push_str(t),
                Piece::Close(_) => {}
            }
        }
        assert_eq!(open[0], ("A", Some("/s?a=1&b=2".into())));
        assert_eq!(open.len(), 3);
        assert_eq!(visible(&text), "Tom & J's x");
        assert_eq!(attribute(r#" checked src = "a b" "#, "src").unwrap(), "a b");
        assert_eq!(attribute(" checked ", "checked").unwrap(), "");
        assert_eq!(decode("a & b &unknown; &#x41;"), "a & b &unknown; A");
        assert_eq!(pieces("<a href=\"never closed").count(), 1);
    }
}
