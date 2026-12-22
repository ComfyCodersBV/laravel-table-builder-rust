use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};

use crate::csv::{is_php_numeric, php_float};
use crate::filter::{OptionValue, ValueType};
use crate::total::php_number;
use crate::{Error, Result};

type CanCallback<T> = Arc<dyn Fn(&T) -> bool + Send + Sync>;
type SaveFuture = Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>>;
type SaveCallback<T> = Arc<dyn Fn(T, Value) -> SaveFuture + Send + Sync>;
type Rule = Arc<dyn Fn(&Value) -> std::result::Result<(), String> + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum EditorType {
    Text,
    Select,
    Number,
    Checkbox,
    Toggle,
}

#[must_use]
pub struct Editable<T> {
    editor_type: EditorType,
    options: Vec<(OptionValue, String)>,
    decimals: u32,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    placeholder: Option<String>,
    required: bool,
    rules: Vec<Rule>,
    can: Option<CanCallback<T>>,
    save_using: Option<SaveCallback<T>>,
}

impl<T> Clone for Editable<T> {
    fn clone(&self) -> Self {
        Self {
            editor_type: self.editor_type,
            options: self.options.clone(),
            decimals: self.decimals,
            min: self.min,
            max: self.max,
            step: self.step,
            placeholder: self.placeholder.clone(),
            required: self.required,
            rules: self.rules.clone(),
            can: self.can.clone(),
            save_using: self.save_using.clone(),
        }
    }
}

impl<T> Editable<T> {
    fn new(editor_type: EditorType) -> Self {
        Self {
            editor_type,
            options: Vec::new(),
            decimals: 0,
            min: None,
            max: None,
            step: None,
            placeholder: None,
            required: false,
            rules: Vec::new(),
            can: None,
            save_using: None,
        }
    }

    pub fn text() -> Self {
        Self::new(EditorType::Text)
    }

    pub fn select<K, L>(options: impl IntoIterator<Item = (K, L)>) -> Self
    where
        K: Into<OptionValue>,
        L: Into<String>,
    {
        let mut editable = Self::new(EditorType::Select);
        editable.options = options
            .into_iter()
            .map(|(value, label)| (value.into(), label.into()))
            .collect();
        editable
    }

    pub fn number() -> Self {
        Self::new(EditorType::Number)
    }

    pub fn checkbox() -> Self {
        Self::new(EditorType::Checkbox)
    }

    pub fn toggle() -> Self {
        Self::new(EditorType::Toggle)
    }

    pub fn decimals(mut self, decimals: u32) -> Self {
        self.decimals = decimals;
        self
    }

    pub fn min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }

    pub fn max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn rule(
        mut self,
        rule: impl Fn(&Value) -> std::result::Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        self.rules.push(Arc::new(rule));
        self
    }

    pub fn can(mut self, can: impl Fn(&T) -> bool + Send + Sync + 'static) -> Self {
        self.can = Some(Arc::new(can));
        self
    }

    pub fn save_using<F, Fut>(mut self, save: F) -> Self
    where
        F: Fn(T, Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.save_using = Some(Arc::new(move |row, value| Box::pin(save(row, value))));
        self
    }

    pub(crate) fn has_save_callback(&self) -> bool {
        self.save_using.is_some()
    }

    pub(crate) async fn save(&self, row: T, value: Value) -> laravel::Result<()> {
        match &self.save_using {
            Some(save) => save(row, value).await,
            None => Ok(()),
        }
    }

    pub(crate) fn allows(&self, row: &T) -> bool {
        self.can.as_ref().is_none_or(|can| can(row))
    }

    fn is_boolean(&self) -> bool {
        matches!(self.editor_type, EditorType::Checkbox | EditorType::Toggle)
    }

    pub(crate) fn validate(&self, key: &str) -> Result<()> {
        if self.editor_type == EditorType::Select && self.options.is_empty() {
            return Err(Error::Definition(format!(
                "the select editor of the [{key}] column needs at least one option"
            )));
        }

        if let (Some(min), Some(max)) = (self.min, self.max)
            && min > max
        {
            return Err(Error::Definition(format!(
                "the minimum of the number editor of the [{key}] column cannot be greater than its maximum"
            )));
        }

        if self.step.is_some_and(|step| step <= 0.0) {
            return Err(Error::Definition(format!(
                "the step of the number editor of the [{key}] column must be greater than zero"
            )));
        }

        if key.contains('.') && !self.has_save_callback() {
            return Err(Error::Definition(format!(
                "the editable column [{key}] is on a relationship, so it needs save_using to store its value"
            )));
        }

        Ok(())
    }

    pub(crate) fn props(&self) -> Value {
        json!({
            "type": self.editor_type,
            "options": self
                .options
                .iter()
                .map(|(value, label)| json!({ "value": value.text, "label": label }))
                .collect::<Vec<_>>(),
            "decimals": self.decimals,
            "min": self.min.map(php_number),
            "max": self.max.map(php_number),
            "step": self.step.map(php_number),
            "placeholder": self.placeholder,
            "nullable": !self.is_boolean() && !self.required,
        })
    }

    pub(crate) fn validated(
        &self,
        value: &Value,
        label: &str,
    ) -> std::result::Result<Value, Vec<String>> {
        let messages = self.messages(value, label);

        if !messages.is_empty() {
            return Err(messages);
        }

        Ok(self.normalize(value))
    }

    fn messages(&self, value: &Value, label: &str) -> Vec<String> {
        let mut messages = Vec::new();

        if self.is_boolean() {
            if is_blank(value) {
                messages.push(format!("The {label} field is required."));

                return messages;
            }

            if boolean_value(value).is_none() {
                messages.push(format!("The {label} field must be true or false."));
            }

            return messages;
        }

        if is_blank(value) {
            if self.required {
                messages.push(format!("The {label} field is required."));
            }

            return messages;
        }

        match self.editor_type {
            EditorType::Text if !value.is_string() => {
                messages.push(format!("The {label} field must be a string."));
            }
            EditorType::Select if self.option_for(value).is_none() => {
                messages.push(format!("The selected {label} is invalid."));
            }
            EditorType::Number => self.number_messages(value, label, &mut messages),
            _ => {}
        }

        for rule in &self.rules {
            if let Err(message) = rule(value) {
                messages.push(message);
            }
        }

        messages
    }

    fn number_messages(&self, value: &Value, label: &str, messages: &mut Vec<String>) {
        let Some(number) = numeric_value(value) else {
            messages.push(format!("The {label} field must be a number."));
            return;
        };

        let text = value_text(value);

        if self.decimals == 0 && !is_integer_text(&text) {
            messages.push(format!("The {label} field must be an integer."));
        }

        if self.decimals > 0 && decimal_places(&text).is_none_or(|places| places > self.decimals) {
            messages.push(format!(
                "The {label} field must have 0-{} decimal places.",
                self.decimals
            ));
        }

        if let Some(min) = self.min
            && number < min
        {
            messages.push(format!(
                "The {label} field must be at least {}.",
                php_float(min)
            ));
        }

        if let Some(max) = self.max
            && number > max
        {
            messages.push(format!(
                "The {label} field must not be greater than {}.",
                php_float(max)
            ));
        }
    }

    fn option_for(&self, value: &Value) -> Option<&OptionValue> {
        let text = match value {
            Value::String(_) | Value::Number(_) | Value::Bool(_) => value_text(value),
            _ => return None,
        };

        self.options
            .iter()
            .map(|(option, _)| option)
            .find(|option| option.text == text)
    }

    fn normalize(&self, value: &Value) -> Value {
        if is_blank(value) && self.is_boolean() {
            return Value::Bool(false);
        }

        if is_blank(value) {
            return Value::Null;
        }

        match self.editor_type {
            EditorType::Checkbox | EditorType::Toggle => {
                Value::Bool(boolean_value(value).unwrap_or(false))
            }
            EditorType::Number => {
                let number = numeric_value(value).unwrap_or_default();

                if self.decimals == 0 {
                    return value_text(value)
                        .parse::<i64>()
                        .map_or(Value::Null, Value::from);
                }

                let factor = 10_f64.powi(i32::try_from(self.decimals).unwrap_or(i32::MAX));

                php_number((number * factor).round() / factor)
            }
            EditorType::Select => match self.option_for(value) {
                Some(option) if option.value_type != ValueType::Text => option
                    .text
                    .parse::<i64>()
                    .map_or_else(|_| Value::String(option.text.clone()), Value::from),
                Some(option) => Value::String(option.text.clone()),
                None => Value::String(value_text(value)),
            },
            EditorType::Text => value.clone(),
        }
    }
}

pub(crate) fn is_blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        _ => false,
    }
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "1".to_owned(),
        Value::Bool(false) => String::new(),
        Value::Number(number) => match number.as_f64() {
            Some(float) if number.is_f64() => php_float(float),
            _ => number.to_string(),
        },
        other => other.to_string(),
    }
}

fn boolean_value(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(flag) => Some(*flag),
        Value::Number(number) => match number.as_i64() {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        },
        Value::String(text) => match text.as_str() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn numeric_value(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => php_numeric(text),
        _ => None,
    }
}

fn php_numeric(text: &str) -> Option<f64> {
    if !is_php_numeric(text) {
        return None;
    }

    text.trim_matches([' ', '\t', '\n', '\r', '\u{0b}', '\u{0c}'])
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

fn is_integer_text(text: &str) -> bool {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);

    !digits.is_empty()
        && digits.chars().all(|character| character.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
        && text.parse::<i64>().is_ok()
}

fn decimal_places(text: &str) -> Option<u32> {
    let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));

    let digits_only = |part: &str| part.chars().all(|character| character.is_ascii_digit());

    if !digits_only(whole) || !digits_only(fraction) {
        return None;
    }

    u32::try_from(fraction.len()).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::Editable;

    fn number() -> Editable<()> {
        Editable::number().min(0.0).max(1000.0)
    }

    #[test]
    fn it_normalizes_the_value_of_every_editor_type() {
        assert_eq!(number().validated(&json!("1000"), "Price"), Ok(json!(1000)));
        assert!(
            Editable::<()>::number()
                .decimals(2)
                .validated(&json!("1.255"), "Price")
                .is_err()
        );
        assert_eq!(
            Editable::<()>::number()
                .decimals(2)
                .validated(&json!(1.25), "Price"),
            Ok(json!(1.25))
        );
        assert_eq!(
            Editable::<()>::toggle().validated(&json!("1"), "Active"),
            Ok(Value::Bool(true))
        );
        assert_eq!(
            Editable::<()>::select([(1, "Fruit"), (2, "Vegetables")])
                .validated(&json!("2"), "Category"),
            Ok(json!(2))
        );
        assert_eq!(
            Editable::<()>::select([("office", "Office")]).validated(&json!(""), "Category"),
            Ok(Value::Null)
        );
        assert_eq!(
            Editable::<()>::text().validated(&json!("Pear"), "Name"),
            Ok(json!("Pear"))
        );
    }

    #[test]
    fn it_refuses_values_that_do_not_fit_the_editor() {
        let refused =
            |editable: Editable<()>, value: Value| editable.validated(&value, "Price").unwrap_err();

        assert_eq!(
            refused(number(), json!(-1)),
            ["The Price field must be at least 0."]
        );
        assert_eq!(
            refused(number(), json!(1001)),
            ["The Price field must not be greater than 1000."]
        );
        assert_eq!(
            refused(number(), json!(1.5)),
            ["The Price field must be an integer."]
        );
        assert_eq!(
            refused(number(), json!("ten")),
            ["The Price field must be a number."]
        );
        assert_eq!(
            refused(Editable::text(), json!({})),
            ["The Price field must be a string."]
        );
        assert_eq!(
            refused(Editable::number(), json!("99999999999999999999")),
            ["The Price field must be an integer."]
        );
        assert_eq!(
            refused(Editable::number().decimals(1).min(0.3), json!(0.1)),
            ["The Price field must be at least 0.3."]
        );
        assert_eq!(
            refused(Editable::number().max(1e15), json!(2e15)),
            [
                "The Price field must be an integer.",
                "The Price field must not be greater than 1.0E+15."
            ]
        );
        assert_eq!(
            refused(Editable::number().decimals(2), json!(1.234)),
            ["The Price field must have 0-2 decimal places."]
        );
        assert_eq!(
            refused(Editable::checkbox(), json!("yes")),
            ["The Price field must be true or false."]
        );
        assert_eq!(
            refused(Editable::toggle(), Value::Null),
            ["The Price field is required."]
        );
        assert_eq!(
            refused(Editable::select([(1, "Fruit")]), json!("3")),
            ["The selected Price is invalid."]
        );
        assert_eq!(
            refused(Editable::text(), json!(5)),
            ["The Price field must be a string."]
        );
        assert_eq!(
            refused(Editable::text().required(), json!("")),
            ["The Price field is required."]
        );
        assert_eq!(
            refused(
                Editable::text().rule(|value| match value.as_str() {
                    Some(text) if text.chars().count() > 10 => {
                        Err("The Price field must not be greater than 10 characters.".to_owned())
                    }
                    _ => Ok(()),
                }),
                json!("Pineapple juice")
            ),
            ["The Price field must not be greater than 10 characters."]
        );
    }

    #[test]
    fn it_refuses_an_editor_that_cannot_work() {
        assert!(
            Editable::<()>::select(Vec::<(i64, &str)>::new())
                .validate("category")
                .is_err()
        );
        assert!(
            Editable::<()>::number()
                .min(5.0)
                .max(1.0)
                .validate("price")
                .is_err()
        );
        assert!(
            Editable::<()>::number()
                .step(0.0)
                .validate("price")
                .is_err()
        );
        assert!(Editable::<()>::text().validate("supplier.name").is_err());
        assert!(
            Editable::<()>::text()
                .save_using(|(), _| async { Ok(()) })
                .validate("supplier.name")
                .is_ok()
        );
    }
}
