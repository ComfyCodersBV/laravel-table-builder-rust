use laravel::db::{Builder, Condition, col};
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use serde_json::{Value, json};

use crate::date::valid_date;
use crate::filter::Filter;
use crate::number::NumberCondition;
use crate::scope::ColumnScope;
use crate::search::PHP_TRIMMED_CHARACTERS;
use crate::translations::translation;

const DATE_OPERATORS: [&str; 4] = [">=", "<=", ">", "<"];
const PCRE_WHITESPACE: [char; 6] = [' ', '\t', '\n', '\u{b}', '\u{c}', '\r'];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchToken {
    raw: String,
    key: String,
    values: Vec<String>,
    negated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DateCondition {
    from: Option<Date>,
    to: Option<Date>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TokenValue {
    Text(String),
    Number(NumberCondition),
    Date(DateCondition),
}

pub(crate) struct ResolvedToken {
    pub(crate) filter: usize,
    pub(crate) values: Vec<TokenValue>,
    pub(crate) negated: bool,
}

pub(crate) struct ParsedSearch {
    pub(crate) tokens: Vec<ResolvedToken>,
    pub(crate) free_text: String,
    notices: Vec<Value>,
}

pub(crate) enum Refusal {
    UnknownValue(Option<String>),
    InvalidNumber,
    InvalidDate,
    InvalidValue,
    Message(String),
}

pub(crate) struct TokenScope<'scope> {
    pub(crate) columns: &'scope ColumnScope,
    pub(crate) display_timezone: Option<&'scope TimeZone>,
    pub(crate) base: &'scope Builder,
    pub(crate) row_key: String,
}

impl TokenScope<'_> {
    pub(crate) fn matching_rows(
        &self,
        narrow: impl FnOnce(Builder) -> Builder,
    ) -> Option<Condition> {
        let rows = self
            .base
            .clone()
            .unordered()
            .select([self.row_key.as_str()]);
        let narrowed = narrow(rows.clone());

        if !adds_conditions(&narrowed, &rows) {
            return None;
        }

        Some(col(&self.row_key).is_in(narrowed))
    }
}

fn adds_conditions(narrowed: &Builder, rows: &Builder) -> bool {
    let (Ok(narrowed), Ok(rows)) = (narrowed.to_sql(), rows.to_sql()) else {
        return true;
    };

    narrowed.text() != rows.text() || narrowed.bindings().len() != rows.bindings().len()
}

impl ResolvedToken {
    pub(crate) fn text_values(&self) -> Vec<String> {
        self.values
            .iter()
            .filter_map(|value| match value {
                TokenValue::Text(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
}

impl DateCondition {
    pub(crate) fn parse(value: &str, today: Date) -> Option<Self> {
        if let Some((from, to)) = value.split_once("..") {
            return Self::range(from, to, today);
        }

        let Some((operator, date)) = DATE_OPERATORS
            .iter()
            .find_map(|operator| value.strip_prefix(operator).map(|date| (*operator, date)))
        else {
            let date = search_date(value, today)?;

            return Some(Self {
                from: Some(date),
                to: Some(date),
            });
        };

        let date = search_date(date, today)?;

        Some(match operator {
            ">" => Self {
                from: Some(date.checked_add(1.day()).ok()?),
                to: None,
            },
            ">=" => Self {
                from: Some(date),
                to: None,
            },
            "<" => Self {
                from: None,
                to: Some(date.checked_sub(1.day()).ok()?),
            },
            _ => Self {
                from: None,
                to: Some(date),
            },
        })
    }

    fn range(from: &str, to: &str, today: Date) -> Option<Self> {
        let from_date = search_date(from, today);
        let to_date = search_date(to, today);

        let is_filled = |bound: &str| !bound.trim_matches(PHP_TRIMMED_CHARACTERS).is_empty();

        if (is_filled(from) && from_date.is_none()) || (is_filled(to) && to_date.is_none()) {
            return None;
        }

        if from_date.is_none() && to_date.is_none() {
            return None;
        }

        Some(Self {
            from: from_date,
            to: to_date,
        })
    }

    pub(crate) fn filter_value(&self) -> String {
        let text = |date: Option<Date>| date.map(|date| date.to_string()).unwrap_or_default();

        format!("{}..{}", text(self.from), text(self.to))
    }
}

fn search_date(value: &str, today: Date) -> Option<Date> {
    let value = value.trim_matches(PHP_TRIMMED_CHARACTERS).to_lowercase();

    match value.as_str() {
        "today" => Some(today),
        "yesterday" => today.checked_sub(1.day()).ok(),
        _ => valid_date(&value),
    }
}

pub(crate) fn today(time_zone: Option<&TimeZone>) -> Date {
    laravel::now()
        .with_time_zone(time_zone.cloned().unwrap_or(TimeZone::UTC))
        .date()
}

pub(crate) fn is_valid_key(key: &str) -> bool {
    let mut characters = key.chars();

    let Some(first) = characters.next() else {
        return false;
    };

    (first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '.'
        })
}

pub(crate) fn tokenize(input: &str) -> (Vec<SearchToken>, String) {
    let mut tokens = Vec::new();
    let mut free_text = Vec::new();

    for chunk in chunks(input) {
        match token(&chunk) {
            Some(token) => tokens.push(token),
            None => free_text.push(chunk),
        }
    }

    (tokens, free_text.join(" "))
}

fn token(chunk: &str) -> Option<SearchToken> {
    let (negated, rest) = match chunk.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, chunk),
    };

    let (key, value) = rest.split_once(':')?;

    if !is_valid_key(key) {
        return None;
    }

    Some(SearchToken {
        raw: chunk.to_owned(),
        key: key.to_owned(),
        values: values(value),
        negated,
    })
}

fn chunks(input: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut quoted = false;

    for character in input.chars() {
        if character == '"' {
            quoted = !quoted;
        }

        if !quoted && PCRE_WHITESPACE.contains(&character) {
            chunks.push(std::mem::take(&mut current));

            continue;
        }

        current.push(character);
    }

    chunks.push(current);

    chunks
        .into_iter()
        .filter(|chunk| !chunk.is_empty())
        .collect()
}

fn values(raw: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut current = String::new();
    let mut quoted = false;

    for character in raw.chars() {
        if character == '"' {
            quoted = !quoted;

            continue;
        }

        if !quoted && character == ',' {
            values.push(std::mem::take(&mut current));

            continue;
        }

        current.push(character);
    }

    values.push(current);

    values
        .iter()
        .map(|value| value.trim_matches(PHP_TRIMMED_CHARACTERS))
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect()
}

fn searchable_filters(filters: &[Filter]) -> Vec<(String, usize)> {
    let mut searchable: Vec<(String, usize)> = Vec::new();

    for (index, filter) in filters.iter().enumerate() {
        let Some(key) = filter.syntax_key().filter(|key| is_valid_key(key)) else {
            continue;
        };

        let lowercase = key.to_lowercase();

        match searchable
            .iter_mut()
            .find(|(existing, _)| *existing == lowercase)
        {
            Some(existing) => existing.1 = index,
            None => searchable.push((lowercase, index)),
        }
    }

    searchable
}

pub(crate) fn resolve(
    input: &str,
    filters: &[Filter],
    display_timezones: &[Option<TimeZone>],
) -> ParsedSearch {
    let searchable = searchable_filters(filters);
    let (tokens, free_text) = tokenize(input);
    let mut resolved = Vec::new();
    let mut notices = Vec::new();

    'tokens: for token in tokens {
        if token.values.is_empty() {
            continue;
        }

        let lowercase = token.key.to_lowercase();

        let Some(&(_, index)) = searchable.iter().find(|(key, _)| *key == lowercase) else {
            let keys: Vec<&str> = searchable
                .iter()
                .filter_map(|(_, index)| filters[*index].syntax_key())
                .collect();
            let suggestion = closest(&token.key, &keys);

            notices.push(notice(
                &token.raw,
                message("unknown_key", &[("key", &token.key)], suggestion),
            ));

            continue;
        };

        let filter = &filters[index];
        let time_zone = display_timezones.get(index).and_then(Option::as_ref);
        let mut values = Vec::new();

        for value in &token.values {
            match filter.resolve_token_value(value, time_zone) {
                Ok(resolved_value) => values.push(resolved_value),
                Err(refusal) => {
                    notices.push(notice(
                        &token.raw,
                        refusal_message(refusal, filter.label_text(), value),
                    ));

                    continue 'tokens;
                }
            }
        }

        resolved.push(ResolvedToken {
            filter: index,
            values,
            negated: token.negated,
        });
    }

    ParsedSearch {
        tokens: resolved,
        free_text,
        notices,
    }
}

pub(crate) fn props(filters: &[Filter], search: Option<&ParsedSearch>) -> Value {
    let keys: Vec<Value> = searchable_filters(filters)
        .iter()
        .map(|(_, index)| filters[*index].syntax_props())
        .collect();

    json!({
        "keys": keys,
        "notices": search.map_or_else(Vec::new, |search| search.notices.clone()),
    })
}

fn refusal_message(refusal: Refusal, label: &str, value: &str) -> String {
    let replacements = [("value", value), ("label", label)];

    match refusal {
        Refusal::UnknownValue(suggestion) => message("unknown_value", &replacements, suggestion),
        Refusal::InvalidNumber => message("invalid_number", &replacements, None),
        Refusal::InvalidDate => message("invalid_date", &replacements, None),
        Refusal::InvalidValue => message("invalid_value", &replacements, None),
        Refusal::Message(text) => text,
    }
}

fn notice(token: &str, message: String) -> Value {
    json!({
        "token": token,
        "message": message,
    })
}

fn message(key: &str, replacements: &[(&str, &str)], suggestion: Option<String>) -> String {
    let text = replace_placeholders(translation("search_syntax", key), replacements);

    let Some(suggestion) = suggestion else {
        return text;
    };

    let did_you_mean = replace_placeholders(
        translation("search_syntax", "did_you_mean"),
        &[("suggestion", suggestion.as_str())],
    );

    format!("{text} {did_you_mean}")
}

fn replace_placeholders(text: &str, replacements: &[(&str, &str)]) -> String {
    let mut replaced = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(position) = rest.find(':') {
        replaced.push_str(&rest[..position]);

        let after = &rest[position + 1..];

        let Some((name, value)) = replacements
            .iter()
            .filter(|(name, _)| after.starts_with(name))
            .max_by_key(|(name, _)| name.len())
        else {
            replaced.push(':');
            rest = after;

            continue;
        };

        replaced.push_str(value);
        rest = &after[name.len()..];
    }

    replaced.push_str(rest);

    replaced
}

pub(crate) fn closest(needle: &str, candidates: &[&str]) -> Option<String> {
    let needle = needle.to_lowercase();
    let threshold = (needle.chars().count() / 3).max(1);
    let mut best: Option<(&str, usize)> = None;

    for candidate in candidates {
        let distance = levenshtein(needle.as_bytes(), candidate.to_lowercase().as_bytes());

        if distance <= threshold && best.is_none_or(|(_, best_distance)| distance < best_distance) {
            best = Some((candidate, distance));
        }
    }

    best.map(|(candidate, _)| candidate.to_owned())
}

fn levenshtein(from: &[u8], to: &[u8]) -> usize {
    let mut previous: Vec<usize> = (0..=to.len()).collect();

    for (from_index, from_byte) in from.iter().enumerate() {
        let mut current = vec![from_index + 1];

        for (to_index, to_byte) in to.iter().enumerate() {
            let substitution = previous[to_index] + usize::from(from_byte != to_byte);
            let insertion = current[to_index] + 1;
            let deletion = previous[to_index + 1] + 1;

            current.push(substitution.min(insertion).min(deletion));
        }

        previous = current;
    }

    previous[to.len()]
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::date;

    use super::{
        DateCondition, SearchToken, closest, is_valid_key, levenshtein, replace_placeholders,
        tokenize,
    };

    fn token(key: &str, values: &[&str], negated: bool) -> SearchToken {
        SearchToken {
            raw: String::new(),
            key: key.to_owned(),
            values: values.iter().map(|value| (*value).to_owned()).collect(),
            negated,
        }
    }

    fn tokens(input: &str) -> Vec<SearchToken> {
        tokenize(input)
            .0
            .into_iter()
            .map(|parsed| SearchToken {
                raw: String::new(),
                ..parsed
            })
            .collect()
    }

    #[test]
    fn it_splits_key_value_tokens_from_the_free_text() {
        let (parsed, free_text) = tokenize(r#"john status:open "big deal" doe"#);

        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].raw, "status:open");
        assert_eq!(
            tokens(r#"john status:open "big deal" doe"#),
            [token("status", &["open"], false)]
        );
        assert_eq!(free_text, r#"john "big deal" doe"#);
    }

    #[test]
    fn it_reads_a_list_a_negation_and_quoted_values() {
        assert_eq!(
            tokens(r#"-status:open,"in progress" company:"Acme, Inc""#),
            [
                token("status", &["open", "in progress"], true),
                token("company", &["Acme, Inc"], false),
            ]
        );
    }

    #[test]
    fn it_keeps_a_token_without_a_value_and_drops_empty_list_entries() {
        assert_eq!(
            tokens("status: country:nl,,be"),
            [
                token("status", &[], false),
                token("country", &["nl", "be"], false),
            ]
        );
    }

    #[test]
    fn it_treats_a_quoted_term_a_time_and_a_lone_minus_as_free_text() {
        let (parsed, free_text) = tokenize(r#""status:open" 10:30 -foo --a:b"#);

        assert!(parsed.is_empty());
        assert_eq!(free_text, r#""status:open" 10:30 -foo --a:b"#);
    }

    #[test]
    fn it_splits_on_ascii_whitespace_only_like_pcre_without_unicode_properties() {
        let (parsed, free_text) = tokenize("status:open\u{a0}x\tsku:a");

        assert_eq!(
            parsed
                .iter()
                .map(|token| token.values.clone())
                .collect::<Vec<_>>(),
            [vec!["open\u{a0}x".to_owned()], vec!["a".to_owned()]]
        );
        assert!(free_text.is_empty());
    }

    #[test]
    fn it_accepts_keys_like_the_php_key_pattern() {
        for valid in ["status", "_hidden", "supplier.name", "Category_2"] {
            assert!(is_valid_key(valid), "{valid} is a key");
        }

        for invalid in ["", "2fa", "stock keeping", "a-b", "é"] {
            assert!(!is_valid_key(invalid), "{invalid} is no key");
        }
    }

    #[test]
    fn it_parses_date_conditions_from_a_given_day() {
        let today = date(2026, 3, 11);
        let parsed = |value: &str| {
            DateCondition::parse(value, today).map(|condition| condition.filter_value())
        };

        assert_eq!(parsed("today").as_deref(), Some("2026-03-11..2026-03-11"));
        assert_eq!(
            parsed(" Yesterday").as_deref(),
            Some("2026-03-10..2026-03-10")
        );
        assert_eq!(
            parsed("2026-01-01").as_deref(),
            Some("2026-01-01..2026-01-01")
        );
        assert_eq!(parsed(">2026-01-01").as_deref(), Some("2026-01-02.."));
        assert_eq!(parsed(">=2026-01-01").as_deref(), Some("2026-01-01.."));
        assert_eq!(parsed("<2026-01-01").as_deref(), Some("..2025-12-31"));
        assert_eq!(parsed("<=today").as_deref(), Some("..2026-03-11"));
        assert_eq!(
            parsed("2026-01-01..2026-01-31").as_deref(),
            Some("2026-01-01..2026-01-31")
        );
        assert_eq!(parsed("..yesterday").as_deref(), Some("..2026-03-10"));

        for invalid in ["2026-02-30", "soon", "..", "2026-01-01..later", "=today"] {
            assert_eq!(parsed(invalid), None, "{invalid} is no date condition");
        }
    }

    #[test]
    fn it_suggests_the_closest_candidate_within_a_third_of_the_length() {
        assert_eq!(
            closest("catgory", &["price", "category"]).as_deref(),
            Some("category")
        );
        assert_eq!(
            closest("gardne", &["1", "Garden", "2", "Indoor"]).as_deref(),
            Some("Garden")
        );
        assert_eq!(closest("kitchen", &["Garden", "Indoor"]), None);
        assert_eq!(closest("x", &["y"]).as_deref(), Some("y"));
        assert_eq!(levenshtein(b"kitten", b"sitting"), 3);
    }

    #[test]
    fn it_replaces_placeholders_once_like_laravel() {
        assert_eq!(
            replace_placeholders(
                r#"Unknown value ":value" for :label."#,
                &[("value", ":label"), ("label", "Category")]
            ),
            r#"Unknown value ":label" for Category."#
        );
        assert_eq!(replace_placeholders("10:30 :other", &[]), "10:30 :other");
    }
}
