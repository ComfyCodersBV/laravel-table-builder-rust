use std::sync::Arc;

use laravel::str::Str;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{Error, Result};

pub const DEFAULT_ROW_ACTION_ICONS: [(&str, &str); 2] = [("edit", "pencil"), ("delete", "trash-2")];

type Text<T> = Arc<dyn Fn(&T) -> Option<String> + Send + Sync>;
type Check<T> = Arc<dyn Fn(&T) -> bool + Send + Sync>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    #[default]
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Variant {
    Default,
    Success,
    Destructive,
    #[default]
    Outline,
    Secondary,
    Ghost,
    Link,
}

enum Resolved<T> {
    Fixed(Option<String>),
    PerRow(Text<T>),
}

impl<T> Resolved<T> {
    fn for_row(&self, row: &T) -> Option<String> {
        match self {
            Self::Fixed(text) => text.clone(),
            Self::PerRow(text) => text(row),
        }
    }
}

impl<T> Clone for Resolved<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Fixed(text) => Self::Fixed(text.clone()),
            Self::PerRow(text) => Self::PerRow(Arc::clone(text)),
        }
    }
}

enum Visibility<T> {
    Fixed(bool),
    PerRow(Check<T>),
}

impl<T> Clone for Visibility<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Fixed(visible) => Self::Fixed(*visible),
            Self::PerRow(check) => Self::PerRow(Arc::clone(check)),
        }
    }
}

enum Disabled<T> {
    Fixed(bool, Option<String>),
    PerRow(Check<T>),
    PerRowWithReason(Text<T>),
}

impl<T> Clone for Disabled<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Fixed(disabled, reason) => Self::Fixed(*disabled, reason.clone()),
            Self::PerRow(check) => Self::PerRow(Arc::clone(check)),
            Self::PerRowWithReason(reason) => Self::PerRowWithReason(Arc::clone(reason)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Download {
    No,
    Yes,
    As(String),
}

#[must_use]
pub struct RowAction<T> {
    pub(crate) key: String,
    label: String,
    url: Option<Resolved<T>>,
    pub(crate) method: Method,
    confirm: Resolved<T>,
    variant: Variant,
    visible: Visibility<T>,
    disabled: Disabled<T>,
    download: Download,
    icon: Resolved<T>,
    icon_only: Option<bool>,
    new_tab: bool,
    replace: Option<bool>,
    preserve_state: Option<bool>,
    preserve_scroll: Option<bool>,
    only: Vec<String>,
}

impl<T> Clone for RowAction<T> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            label: self.label.clone(),
            url: self.url.clone(),
            method: self.method,
            confirm: self.confirm.clone(),
            variant: self.variant,
            visible: self.visible.clone(),
            disabled: self.disabled.clone(),
            download: self.download.clone(),
            icon: self.icon.clone(),
            icon_only: self.icon_only,
            new_tab: self.new_tab,
            replace: self.replace,
            preserve_state: self.preserve_state,
            preserve_scroll: self.preserve_scroll,
            only: self.only.clone(),
        }
    }
}

impl<T> RowAction<T> {
    pub fn new(label: impl Into<String>) -> Self {
        let label = label.into();

        Self {
            key: label.slug(),
            label,
            url: None,
            method: Method::Get,
            confirm: Resolved::Fixed(None),
            variant: Variant::Outline,
            visible: Visibility::Fixed(true),
            disabled: Disabled::Fixed(false, None),
            download: Download::No,
            icon: Resolved::Fixed(None),
            icon_only: None,
            new_tab: false,
            replace: None,
            preserve_state: None,
            preserve_scroll: None,
            only: Vec::new(),
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        let key = key.into();

        if !key.is_empty() {
            self.key = key;
        }

        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(Resolved::Fixed(Some(url.into())));
        self
    }

    pub fn url_for<U: Into<Option<String>>>(
        mut self,
        url: impl Fn(&T) -> U + Send + Sync + 'static,
    ) -> Self {
        self.url = Some(Resolved::PerRow(Arc::new(move |row| url(row).into())));
        self
    }

    pub fn method(mut self, method: Method) -> Self {
        self.method = method;
        self
    }

    pub fn confirm(mut self, confirm: impl Into<String>) -> Self {
        self.confirm = Resolved::Fixed(Some(confirm.into()));
        self
    }

    pub fn confirm_for<C: Into<Option<String>>>(
        mut self,
        confirm: impl Fn(&T) -> C + Send + Sync + 'static,
    ) -> Self {
        self.confirm = Resolved::PerRow(Arc::new(move |row| {
            confirm(row).into().filter(|text| !text.is_empty())
        }));
        self
    }

    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = Visibility::Fixed(visible);
        self
    }

    pub fn visible_when(mut self, visible: impl Fn(&T) -> bool + Send + Sync + 'static) -> Self {
        self.visible = Visibility::PerRow(Arc::new(visible));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = Disabled::Fixed(disabled, None);
        self
    }

    pub fn disabled_because(mut self, reason: impl Into<String>) -> Self {
        let reason = reason.into();

        self.disabled = if reason.is_empty() {
            Disabled::Fixed(false, None)
        } else {
            Disabled::Fixed(true, Some(reason))
        };
        self
    }

    pub fn disabled_when(mut self, disabled: impl Fn(&T) -> bool + Send + Sync + 'static) -> Self {
        self.disabled = Disabled::PerRow(Arc::new(disabled));
        self
    }

    pub fn disabled_because_of<R: Into<Option<String>>>(
        mut self,
        reason: impl Fn(&T) -> R + Send + Sync + 'static,
    ) -> Self {
        self.disabled = Disabled::PerRowWithReason(Arc::new(move |row| reason(row).into()));
        self
    }

    pub fn download(mut self) -> Self {
        self.download = Download::Yes;
        self
    }

    pub fn download_as(mut self, filename: impl Into<String>) -> Self {
        let filename = filename.into();

        self.download = if filename.is_empty() {
            Download::No
        } else {
            Download::As(filename)
        };
        self
    }

    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Resolved::Fixed(Some(icon.into()).filter(|icon| !icon.is_empty()));
        self
    }

    pub fn icon_for<I: Into<Option<String>>>(
        mut self,
        icon: impl Fn(&T) -> I + Send + Sync + 'static,
    ) -> Self {
        self.icon = Resolved::PerRow(Arc::new(move |row| {
            icon(row).into().filter(|icon| !icon.is_empty())
        }));
        self
    }

    pub fn icon_only(mut self, icon_only: bool) -> Self {
        self.icon_only = Some(icon_only);
        self
    }

    pub fn new_tab(mut self) -> Self {
        self.new_tab = true;
        self
    }

    pub fn replace(mut self, replace: bool) -> Self {
        self.replace = Some(replace);
        self
    }

    pub fn preserve_state(mut self, preserve_state: bool) -> Self {
        self.preserve_state = Some(preserve_state);
        self
    }

    pub fn preserve_scroll(mut self, preserve_scroll: bool) -> Self {
        self.preserve_scroll = Some(preserve_scroll);
        self
    }

    pub fn only<I, S>(mut self, props: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.only = props.into_iter().map(Into::into).collect();
        self
    }

    fn visit_options(&self) -> Map<String, Value> {
        let mut visit = Map::new();

        for (key, option) in [
            ("replace", self.replace),
            ("preserveState", self.preserve_state),
            ("preserveScroll", self.preserve_scroll),
        ] {
            if let Some(option) = option {
                visit.insert(key.to_owned(), Value::Bool(option));
            }
        }

        if !self.only.is_empty() {
            visit.insert("only".to_owned(), Value::from(self.only.clone()));
        }

        visit
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if self.url.is_none() {
            return Err(Error::Definition(format!(
                "row action [{}] needs a url",
                self.label
            )));
        }

        if self.download != Download::No && self.method != Method::Get {
            return Err(Error::Definition(format!(
                "row action [{}] can only download with the get method",
                self.label
            )));
        }

        if self.new_tab && self.method != Method::Get {
            return Err(Error::Definition(format!(
                "row action [{}] can only open in a new tab with the get method",
                self.label
            )));
        }

        if self.new_tab && self.download != Download::No {
            return Err(Error::Definition(format!(
                "row action [{}] cannot both download and open in a new tab",
                self.label
            )));
        }

        if (self.new_tab || self.download != Download::No) && !self.visit_options().is_empty() {
            return Err(Error::Definition(format!(
                "row action [{}] cannot take visit options when it downloads or opens in a new tab",
                self.label
            )));
        }

        Ok(())
    }

    pub(crate) fn resolve(
        &self,
        row: &T,
        icon_only_by_default: bool,
        default_icon: Option<&str>,
    ) -> Option<Map<String, Value>> {
        let visible = match &self.visible {
            Visibility::Fixed(visible) => *visible,
            Visibility::PerRow(check) => check(row),
        };

        if !visible {
            return None;
        }

        let url = self
            .url
            .as_ref()
            .and_then(|url| url.for_row(row))
            .filter(|url| !url.is_empty())?;

        let (disabled, disabled_reason) = match &self.disabled {
            Disabled::Fixed(disabled, reason) => (*disabled, reason.clone()),
            Disabled::PerRow(check) => (check(row), None),
            Disabled::PerRowWithReason(reason) => {
                let reason = reason(row).filter(|reason| !reason.is_empty());

                (reason.is_some(), reason)
            }
        };

        let mut resolved = Map::new();

        resolved.insert("key".to_owned(), Value::from(self.key.as_str()));
        resolved.insert("label".to_owned(), Value::from(self.label.as_str()));
        resolved.insert("url".to_owned(), Value::from(url));
        resolved.insert("method".to_owned(), json_of(self.method));
        resolved.insert(
            "confirm".to_owned(),
            self.confirm.for_row(row).map_or(Value::Null, Value::from),
        );
        resolved.insert("variant".to_owned(), json_of(self.variant));
        resolved.insert("disabled".to_owned(), Value::Bool(disabled));
        resolved.insert(
            "disabledReason".to_owned(),
            disabled_reason.map_or(Value::Null, Value::from),
        );

        let icon = self
            .icon
            .for_row(row)
            .or_else(|| default_icon.map(str::to_owned));

        if let Some(icon) = icon {
            resolved.insert("icon".to_owned(), Value::from(icon));

            if self.icon_only.unwrap_or(icon_only_by_default) {
                resolved.insert("iconOnly".to_owned(), Value::Bool(true));
            }
        }

        if self.new_tab {
            resolved.insert("newTab".to_owned(), Value::Bool(true));
        }

        let visit = self.visit_options();

        if !visit.is_empty() {
            resolved.insert("visit".to_owned(), Value::Object(visit));
        }

        match &self.download {
            Download::No => {}
            Download::Yes => {
                resolved.insert("download".to_owned(), Value::Bool(true));
            }
            Download::As(filename) => {
                resolved.insert("download".to_owned(), Value::from(filename.as_str()));
            }
        }

        Some(resolved)
    }
}

fn json_of(value: impl Serialize) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}
