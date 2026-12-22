use std::sync::Arc;

use laravel::str::Str;
use serde::Serialize;
use serde_json::{Value, json};

use crate::editable::Editable;
use crate::html::plain_text;
use crate::search::Normalizer;

type Formatter<T> = Arc<dyn Fn(&Value, &T) -> Value + Send + Sync>;
type Link<T> = Arc<dyn Fn(&T) -> Option<String> + Send + Sync>;
type HtmlFormatter<T> = Arc<dyn Fn(&Value, &T) -> String + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Breakpoint {
    Sm,
    Md,
    Lg,
    Xl,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
}

pub(crate) enum Format<T> {
    Escaped(Formatter<T>),
    Html(HtmlFormatter<T>),
}

impl<T> Clone for Format<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Escaped(format) => Self::Escaped(Arc::clone(format)),
            Self::Html(format) => Self::Html(Arc::clone(format)),
        }
    }
}

#[must_use]
pub struct Column<T> {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) can_be_hidden: Option<bool>,
    pub(crate) hidden: bool,
    pub(crate) sortable: bool,
    pub(crate) searchable: bool,
    pub(crate) normalize_search: Option<Normalizer>,
    pub(crate) highlight: Option<bool>,
    pub(crate) class: String,
    pub(crate) head_class: String,
    pub(crate) hide_below: Option<Breakpoint>,
    pub(crate) alignment: Alignment,
    pub(crate) clickable: bool,
    pub(crate) boolean: bool,
    pub(crate) format: Option<Format<T>>,
    pub(crate) export_as: Option<Formatter<T>>,
    pub(crate) export: bool,
    url: Option<Link<T>>,
    pub(crate) editable: Option<Editable<T>>,
}

impl<T> Clone for Column<T> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            label: self.label.clone(),
            can_be_hidden: self.can_be_hidden,
            hidden: self.hidden,
            sortable: self.sortable,
            searchable: self.searchable,
            normalize_search: self.normalize_search.clone(),
            highlight: self.highlight,
            class: self.class.clone(),
            head_class: self.head_class.clone(),
            hide_below: self.hide_below,
            alignment: self.alignment,
            clickable: self.clickable,
            boolean: self.boolean,
            format: self.format.clone(),
            export_as: self.export_as.clone(),
            export: self.export,
            url: self.url.clone(),
            editable: self.editable.clone(),
        }
    }
}

impl<T> Column<T> {
    pub fn new(key: impl Into<String>) -> Self {
        let key = key.into();

        Self {
            label: key.replace('.', " ").headline(),
            key,
            can_be_hidden: None,
            hidden: false,
            sortable: false,
            searchable: false,
            normalize_search: None,
            highlight: None,
            class: String::new(),
            head_class: String::new(),
            hide_below: None,
            alignment: Alignment::Left,
            clickable: true,
            boolean: false,
            format: None,
            export_as: None,
            export: true,
            url: None,
            editable: None,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }

    pub fn normalize_search(
        mut self,
        normalize: impl Fn(&str) -> String + Send + Sync + 'static,
    ) -> Self {
        self.normalize_search = Some(Arc::new(normalize));
        self
    }

    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub fn can_be_hidden(mut self, can_be_hidden: bool) -> Self {
        self.can_be_hidden = Some(can_be_hidden);
        self
    }

    pub fn highlight(mut self, highlight: bool) -> Self {
        self.highlight = Some(highlight);
        self
    }

    pub fn class(mut self, class: impl Into<String>) -> Self {
        self.class = class.into();
        self
    }

    pub fn head_class(mut self, class: impl Into<String>) -> Self {
        self.head_class = class.into();
        self
    }

    pub fn hide_below(mut self, breakpoint: Breakpoint) -> Self {
        self.hide_below = Some(breakpoint);
        self
    }

    pub fn align(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }

    pub fn not_clickable(mut self) -> Self {
        self.clickable = false;
        self
    }

    pub fn boolean(mut self) -> Self {
        self.boolean = true;
        self
    }

    pub fn format(mut self, format: impl Fn(&Value, &T) -> Value + Send + Sync + 'static) -> Self {
        self.format = Some(Format::Escaped(Arc::new(format)));
        self
    }

    pub fn format_html(
        mut self,
        format: impl Fn(&Value, &T) -> String + Send + Sync + 'static,
    ) -> Self {
        self.format = Some(Format::Html(Arc::new(format)));
        self
    }

    pub fn export_as(
        mut self,
        export_as: impl Fn(&Value, &T) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.export_as = Some(Arc::new(export_as));
        self
    }

    pub fn export(mut self, export: bool) -> Self {
        self.export = export;
        self
    }

    pub fn url<U: Into<Option<String>>>(
        mut self,
        url: impl Fn(&T) -> U + Send + Sync + 'static,
    ) -> Self {
        self.url = Some(Arc::new(move |row| url(row).into()));
        self
    }

    pub fn editable(mut self, editable: Editable<T>) -> Self {
        self.editable = Some(editable);
        self
    }

    pub(crate) fn has_url(&self) -> bool {
        self.url.is_some()
    }

    pub(crate) fn url_for(&self, row: &T) -> Option<String> {
        let url = self.url.as_ref()?;

        url(row).filter(|url| !url.is_empty() && url != "0")
    }

    pub(crate) fn export_value(&self, raw: &Value, row: &T) -> Value {
        if let Some(export_as) = &self.export_as {
            return export_as(raw, row);
        }

        match &self.format {
            None => raw.clone(),
            Some(Format::Escaped(format)) => match format(raw, row) {
                Value::Object(mut object) if object.contains_key("label") => {
                    object.remove("label").unwrap_or(Value::Null)
                }
                other => other,
            },
            Some(Format::Html(format)) => Value::String(plain_text(&format(raw, row))),
        }
    }

    pub(crate) fn props(&self, sorted: Option<&'static str>, hidden: bool) -> Value {
        json!({
            "key": self.key,
            "label": self.label,
            "can_be_hidden": self.can_be_hidden.unwrap_or(true),
            "hidden": hidden,
            "sortable": self.sortable,
            "sorted": sorted.map_or(Value::Bool(false), Value::from),
            "highlight": self.highlight.unwrap_or(false),
            "class": self.class,
            "head_class": self.head_class,
            "hide_below": self.hide_below,
            "alignment": self.alignment,
            "clickable": self.clickable,
            "boolean": self.boolean,
            "editable": self.editable.as_ref().map_or(Value::Null, Editable::props),
        })
    }
}
