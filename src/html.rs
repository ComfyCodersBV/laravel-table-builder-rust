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

#[cfg(test)]
mod tests {
    use super::escape;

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
}
