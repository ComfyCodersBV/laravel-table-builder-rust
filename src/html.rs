pub(crate) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());

    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#039;"),
            other => escaped.push(other),
        }
    }

    escaped
}

pub(crate) fn plain_text(html: &str) -> String {
    decode_entities(&strip_tags(html))
        .trim_matches([' ', '\t', '\n', '\r', '\0', '\u{b}'])
        .to_owned()
}

fn strip_tags(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut characters = html.chars().peekable();

    while let Some(character) = characters.next() {
        if character != '<' {
            text.push(character);
            continue;
        }

        if characters.peek().is_none_or(|next| next.is_whitespace()) {
            text.push(character);
            continue;
        }

        let mut quote: Option<char> = None;

        for inside in characters.by_ref() {
            match (quote, inside) {
                (None, '>') => break,
                (None, '"' | '\'') => quote = Some(inside),
                (Some(open), _) if open == inside => quote = None,
                _ => {}
            }
        }
    }

    text
}

fn decode_entities(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];

        let entity = rest[1..]
            .find(';')
            .map(|end| &rest[1..=end])
            .and_then(|name| decode_entity(name).map(|character| (name.len() + 2, character)));

        match entity {
            Some((length, character)) => {
                decoded.push(character);
                rest = &rest[length..];
            }
            None => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }

    decoded.push_str(rest);
    decoded
}

fn decode_entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse::<u32>().ok()?,
            };

            char::from_u32(code).filter(|character| *character != '\0')
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{escape, plain_text};

    #[test]
    fn it_escapes_like_php_htmlspecialchars_with_ent_quotes() {
        assert_eq!(
            escape(r#"Tom & Jerry "mug" <set> 'x'"#),
            "Tom &amp; Jerry &quot;mug&quot; &lt;set&gt; &#039;x&#039;"
        );
    }

    #[test]
    fn it_double_encodes_existing_entities() {
        assert_eq!(escape("&amp;"), "&amp;amp;");
    }

    #[test]
    fn it_turns_html_into_plain_text_like_php_strip_tags_and_html_entity_decode() {
        assert_eq!(
            plain_text(r#" <em>3 products</em> & <a href="x>y">more</a> "#),
            "3 products & more"
        );
        assert_eq!(plain_text("a < b"), "a < b");
        assert_eq!(
            plain_text("Tom &amp; Jerry &quot;mug&quot; &#039;x&#39; &#x20AC;"),
            "Tom & Jerry \"mug\" 'x' €"
        );
        assert_eq!(plain_text("&bogus; &amp"), "&bogus; &amp");
        assert_eq!(plain_text("&nbsp;kept&nbsp;"), "\u{a0}kept\u{a0}");
    }
}
