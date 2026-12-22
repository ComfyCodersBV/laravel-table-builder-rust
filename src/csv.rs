use serde_json::Value;

use crate::translations::translations;

pub(crate) const BYTE_ORDER_MARK: &str = "\u{feff}";

const FORMULA_PREFIXES: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];
const FLOAT_PRECISION: i32 = 14;

#[derive(Debug, Clone)]
pub(crate) struct CsvWriter {
    delimiter: char,
    decimal_separator: String,
    yes: String,
    no: String,
}

impl CsvWriter {
    pub(crate) fn new(delimiter: Option<char>, decimal_separator: Option<&str>) -> Self {
        let decimal_separator = decimal_separator
            .filter(|separator| !separator.is_empty())
            .unwrap_or(".")
            .to_owned();

        let delimiter = delimiter.unwrap_or(if decimal_separator == "," { ';' } else { ',' });

        let words = &translations()["export"];
        let word = |key: &str| words[key].as_str().unwrap_or_default().to_owned();

        Self {
            delimiter,
            decimal_separator,
            yes: word("yes"),
            no: word("no"),
        }
    }

    pub(crate) fn line(&self, cells: &[Value]) -> String {
        let mut line = cells
            .iter()
            .map(|value| self.field(&self.cell(value)))
            .collect::<Vec<_>>()
            .join(&self.delimiter.to_string());

        line.push('\n');
        line
    }

    pub(crate) fn heading(&self, labels: &[String]) -> String {
        let cells: Vec<Value> = labels.iter().cloned().map(Value::String).collect();

        self.line(&cells)
    }

    fn field(&self, cell: &str) -> String {
        let needs_quotes = cell.chars().any(|character| {
            character == self.delimiter || matches!(character, '"' | '\n' | '\r' | '\t' | ' ')
        });

        if !needs_quotes {
            return cell.to_owned();
        }

        format!("\"{}\"", cell.replace('"', "\"\""))
    }

    pub(crate) fn cell(&self, value: &Value) -> String {
        match value {
            Value::Null => String::new(),
            Value::Bool(true) => self.yes.clone(),
            Value::Bool(false) => self.no.clone(),
            Value::Number(number) if number.is_f64() => {
                self.decimal(&php_float(number.as_f64().unwrap_or_default()))
            }
            Value::Number(number) => number.to_string(),
            Value::String(text) => self.text(text),
            Value::Array(values) => self.text(&self.joined(values.iter())),
            Value::Object(values) => self.text(&self.joined(values.values())),
        }
    }

    fn joined<'a>(&self, values: impl Iterator<Item = &'a Value>) -> String {
        values
            .map(|value| self.cell(value))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn decimal(&self, number: &str) -> String {
        number.replace('.', &self.decimal_separator)
    }

    fn text(&self, text: &str) -> String {
        if is_decimal_text(text) {
            return self.decimal(text);
        }

        if is_php_numeric(text) || !text.starts_with(FORMULA_PREFIXES) {
            return text.to_owned();
        }

        format!("'{text}")
    }
}

fn is_decimal_text(text: &str) -> bool {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let unsigned = text.strip_prefix('-').unwrap_or(text);

    let Some((whole, fraction)) = unsigned.split_once('.') else {
        return false;
    };

    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());

    digits(whole) && digits(fraction)
}

pub(crate) fn is_php_numeric(text: &str) -> bool {
    let whitespace = [' ', '\t', '\n', '\r', '\u{b}', '\u{c}'];
    let trimmed = text
        .trim_start_matches(whitespace)
        .trim_end_matches(whitespace);

    let unsigned = trimmed
        .strip_prefix(['+', '-'])
        .unwrap_or(trimmed)
        .as_bytes();

    let mut position = 0;
    let leading_digits = count_digits(&unsigned[position..]);
    position += leading_digits;

    let mut fraction_digits = 0;

    if unsigned.get(position) == Some(&b'.') {
        position += 1;
        fraction_digits = count_digits(&unsigned[position..]);
        position += fraction_digits;
    }

    if leading_digits + fraction_digits == 0 {
        return false;
    }

    if matches!(unsigned.get(position), Some(b'e' | b'E')) {
        let mut exponent = position + 1;

        if matches!(unsigned.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }

        let exponent_digits = count_digits(&unsigned[exponent.min(unsigned.len())..]);

        if exponent_digits == 0 {
            return false;
        }

        position = exponent + exponent_digits;
    }

    position == unsigned.len()
}

fn count_digits(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count()
}

pub(crate) fn php_float(number: f64) -> String {
    if number.is_nan() {
        return "NAN".to_owned();
    }

    if number.is_infinite() {
        return if number > 0.0 { "INF" } else { "-INF" }.to_owned();
    }

    if number == 0.0 {
        return if number.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }

    let scientific = format!("{:.*e}", (FLOAT_PRECISION - 1) as usize, number);
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);

    if !(-4..FLOAT_PRECISION).contains(&exponent) {
        let mantissa = trim_fraction(mantissa);
        let mantissa = if mantissa.contains('.') {
            mantissa
        } else {
            format!("{mantissa}.0")
        };
        let sign = if exponent < 0 { '-' } else { '+' };

        return format!("{mantissa}E{sign}{}", exponent.abs());
    }

    let decimals = usize::try_from(FLOAT_PRECISION - 1 - exponent).unwrap_or(0);

    trim_fraction(&format!("{number:.decimals$}"))
}

fn trim_fraction(number: &str) -> String {
    if !number.contains('.') {
        return number.to_owned();
    }

    number
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{CsvWriter, is_php_numeric, php_float};

    #[test]
    fn it_casts_floats_like_php_with_a_precision_of_14() {
        assert_eq!(php_float(249.0), "249");
        assert_eq!(php_float(12.5), "12.5");
        assert_eq!(php_float(0.1 + 0.2), "0.3");
        assert_eq!(php_float(1e13), "10000000000000");
        assert_eq!(php_float(1e14), "1.0E+14");
        assert_eq!(php_float(123_456_789_012_345.0), "1.2345678901234E+14");
        assert_eq!(php_float(1.5e-5), "1.5E-5");
        assert_eq!(php_float(0.0001), "0.0001");
        assert_eq!(php_float(-0.0), "-0");
        assert_eq!(php_float(-1.5e20), "-1.5E+20");
    }

    #[test]
    fn it_recognises_numbers_like_php_is_numeric() {
        for numeric in [" 5", "5 ", "1e3", ".5", "5.", "+.5e-3", "\t-5", "-12"] {
            assert!(is_php_numeric(numeric), "{numeric:?} is numeric");
        }

        for text in ["-", "0x1A", "", "1e", " ", "=1+1", "-A1"] {
            assert!(!is_php_numeric(text), "{text:?} is not numeric");
        }
    }

    #[test]
    fn it_formats_cells_like_the_php_export() {
        let writer = CsvWriter::new(None, None);

        assert_eq!(writer.cell(&json!(null)), "");
        assert_eq!(writer.cell(&json!(true)), "Yes");
        assert_eq!(writer.cell(&json!(false)), "No");
        assert_eq!(writer.cell(&json!(12)), "12");
        assert_eq!(writer.cell(&json!(12.50)), "12.5");
        assert_eq!(writer.cell(&json!(["a", 1, true])), "a, 1, Yes");
        assert_eq!(writer.cell(&json!({ "first": "a", "second": "b" })), "a, b");
    }

    #[test]
    fn it_guards_against_formulas_but_keeps_numbers() {
        let writer = CsvWriter::new(None, None);

        assert_eq!(writer.cell(&json!("=SUM(A1:A2)")), "'=SUM(A1:A2)");
        assert_eq!(writer.cell(&json!("+31 6 1234")), "'+31 6 1234");
        assert_eq!(writer.cell(&json!("@user")), "'@user");
        assert_eq!(writer.cell(&json!("\tTab")), "'\tTab");
        assert_eq!(writer.cell(&json!("-")), "'-");
        assert_eq!(writer.cell(&json!("-12")), "-12");
        assert_eq!(writer.cell(&json!("+5")), "+5");
        assert_eq!(writer.cell(&json!("[=1]")), "[=1]");
    }

    #[test]
    fn it_uses_the_decimal_separator_for_floats_and_decimal_text() {
        let writer = CsvWriter::new(None, Some(","));

        assert_eq!(writer.cell(&json!(12.5)), "12,5");
        assert_eq!(writer.cell(&json!("-3.75")), "-3,75");
        assert_eq!(writer.cell(&json!("3.")), "3.");
        assert_eq!(writer.cell(&json!("1.2.3")), "1.2.3");
        assert_eq!(writer.cell(&json!("1.5\n")), "1,5\n");
        assert_eq!(writer.line(&[json!(12.5), json!("a")]), "12,5;a\n");
    }

    #[test]
    fn it_quotes_fields_like_php_fputcsv_without_an_escape_character() {
        let writer = CsvWriter::new(None, None);

        assert_eq!(
            writer.line(&[
                json!("plain"),
                json!("a b"),
                json!("x,y"),
                json!("q\"z"),
                json!("l\nm"),
                json!(""),
                json!("back\\slash"),
            ]),
            "plain,\"a b\",\"x,y\",\"q\"\"z\",\"l\nm\",,back\\slash\n"
        );
    }

    #[test]
    fn a_custom_delimiter_quotes_fields_that_hold_it() {
        let writer = CsvWriter::new(Some(';'), None);

        assert_eq!(writer.line(&[json!("a;b"), json!("c,d")]), "\"a;b\";c,d\n");
    }
}
