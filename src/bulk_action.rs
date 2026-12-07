use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::str::Str;
use serde_json::{Map, Value, json};

type BulkFuture = Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>>;
type EachCallback<T> = Arc<dyn Fn(T, Option<String>) -> BulkFuture + Send + Sync>;
type SelectionCallback = Arc<dyn Fn(BulkSelection) -> BulkFuture + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub struct BulkSelection {
    pub ids: Vec<Value>,
    pub choice: Option<String>,
}

#[must_use]
pub struct BulkAction<T> {
    pub(crate) label: String,
    pub(crate) each: Option<EachCallback<T>>,
    pub(crate) before: Option<SelectionCallback>,
    pub(crate) after: Option<SelectionCallback>,
    confirm: Value,
    confirm_text: String,
    confirm_button: String,
    cancel_button: String,
    require_password: Value,
    pub(crate) choices: Vec<(String, String)>,
    choices_label: String,
    button: bool,
    icon: Option<String>,
    pub(crate) authorized: bool,
}

impl<T> Clone for BulkAction<T> {
    fn clone(&self) -> Self {
        Self {
            label: self.label.clone(),
            each: self.each.clone(),
            before: self.before.clone(),
            after: self.after.clone(),
            confirm: self.confirm.clone(),
            confirm_text: self.confirm_text.clone(),
            confirm_button: self.confirm_button.clone(),
            cancel_button: self.cancel_button.clone(),
            require_password: self.require_password.clone(),
            choices: self.choices.clone(),
            choices_label: self.choices_label.clone(),
            button: self.button,
            icon: self.icon.clone(),
            authorized: self.authorized,
        }
    }
}

impl<T> BulkAction<T> {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            each: None,
            before: None,
            after: None,
            confirm: Value::from(""),
            confirm_text: String::new(),
            confirm_button: String::new(),
            cancel_button: String::new(),
            require_password: Value::Bool(false),
            choices: Vec::new(),
            choices_label: String::new(),
            button: false,
            icon: None,
            authorized: true,
        }
    }

    pub fn each<F, Fut>(mut self, each: F) -> Self
    where
        F: Fn(T, Option<String>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.each = Some(Arc::new(move |row, choice| Box::pin(each(row, choice))));
        self
    }

    pub fn before<F, Fut>(mut self, before: F) -> Self
    where
        F: Fn(BulkSelection) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.before = Some(Arc::new(move |selection| Box::pin(before(selection))));
        self
    }

    pub fn after<F, Fut>(mut self, after: F) -> Self
    where
        F: Fn(BulkSelection) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.after = Some(Arc::new(move |selection| Box::pin(after(selection))));
        self
    }

    pub fn confirm(mut self) -> Self {
        self.confirm = Value::Bool(true);
        self
    }

    pub fn confirm_with(mut self, question: impl Into<String>) -> Self {
        self.confirm = Value::String(question.into());
        self
    }

    pub fn confirm_text(mut self, text: impl Into<String>) -> Self {
        self.confirm_text = text.into();
        self
    }

    pub fn confirm_button(mut self, label: impl Into<String>) -> Self {
        self.confirm_button = label.into();
        self
    }

    pub fn cancel_button(mut self, label: impl Into<String>) -> Self {
        self.cancel_button = label.into();
        self
    }

    pub fn require_password(mut self) -> Self {
        self.require_password = Value::from("password");
        self
    }

    pub fn require_password_field(mut self, field: impl Into<String>) -> Self {
        let field = field.into();

        self.require_password = if field.is_empty() {
            Value::Bool(false)
        } else {
            Value::String(field)
        };
        self
    }

    pub fn choices(
        mut self,
        choices: impl IntoIterator<Item = (impl ToString, impl Into<String>)>,
    ) -> Self {
        self.choices = choices
            .into_iter()
            .map(|(value, label)| (value.to_string(), label.into()))
            .collect();
        self
    }

    pub fn choices_label(mut self, label: impl Into<String>) -> Self {
        self.choices_label = label.into();
        self
    }

    pub fn button(mut self, button: bool) -> Self {
        self.button = button;
        self
    }

    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn authorize(mut self, authorized: bool) -> Self {
        self.authorized = authorized;
        self
    }

    pub(crate) fn slug(&self) -> String {
        self.label.slug()
    }

    pub(crate) fn props(
        &self,
        key: usize,
        url: String,
        table_name: &str,
        table_parameters: &Map<String, Value>,
    ) -> Value {
        let mut props = Map::new();

        props.insert("requirePassword".to_owned(), self.require_password.clone());
        props.insert("url".to_owned(), Value::String(url));
        props.insert("key".to_owned(), Value::String(key.to_string()));
        props.insert("label".to_owned(), Value::from(self.label.as_str()));
        props.insert("tableClass".to_owned(), Value::from(table_name));
        props.insert("confirm".to_owned(), self.confirm.clone());
        props.insert(
            "confirmText".to_owned(),
            Value::from(self.confirm_text.as_str()),
        );
        props.insert(
            "confirmButton".to_owned(),
            Value::from(self.confirm_button.as_str()),
        );
        props.insert(
            "cancelButton".to_owned(),
            Value::from(self.cancel_button.as_str()),
        );
        props.insert(
            "tableParameters".to_owned(),
            if table_parameters.is_empty() {
                json!([])
            } else {
                Value::Object(table_parameters.clone())
            },
        );
        props.insert("button".to_owned(), Value::Bool(self.button));
        props.insert(
            "icon".to_owned(),
            self.icon.as_deref().map_or(Value::Null, Value::from),
        );

        if !self.choices.is_empty() {
            props.insert(
                "choices".to_owned(),
                self.choices
                    .iter()
                    .map(|(value, label)| json!({ "value": value, "label": label }))
                    .collect(),
            );
            props.insert(
                "choicesLabel".to_owned(),
                Value::from(self.choices_label.as_str()),
            );
        }

        Value::Object(props)
    }
}
