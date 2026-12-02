use std::sync::Arc;

use serde_json::{Value, json};

use crate::row_action::Method;
use crate::{Error, Result};

type Link<T> = Arc<dyn Fn(&T) -> Option<String> + Send + Sync>;

#[must_use]
pub struct RowLink<T> {
    url: Link<T>,
    modal: bool,
    href: bool,
    new_tab: bool,
    method: Method,
}

impl<T> Clone for RowLink<T> {
    fn clone(&self) -> Self {
        Self {
            url: Arc::clone(&self.url),
            modal: self.modal,
            href: self.href,
            new_tab: self.new_tab,
            method: self.method,
        }
    }
}

impl<T> RowLink<T> {
    pub fn new<U: Into<Option<String>>>(url: impl Fn(&T) -> U + Send + Sync + 'static) -> Self {
        Self {
            url: Arc::new(move |row| url(row).into()),
            modal: false,
            href: false,
            new_tab: false,
            method: Method::Get,
        }
    }

    pub fn modal(mut self) -> Self {
        self.modal = true;
        self
    }

    pub fn href(mut self) -> Self {
        self.href = true;
        self
    }

    pub fn new_tab(mut self) -> Self {
        self.new_tab = true;
        self
    }

    pub fn method(mut self, method: Method) -> Self {
        self.method = method;
        self
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if self.method != Method::Get && (self.modal || self.href || self.new_tab) {
            return Err(Error::Definition(
                "a row link can only be a modal, a plain href or open in a new tab with the get method".to_owned(),
            ));
        }

        Ok(())
    }

    pub(crate) fn url_for(&self, row: &T) -> Value {
        (self.url)(row).map_or(Value::Null, Value::String)
    }

    pub(crate) fn props(&self) -> Value {
        let link_type = if self.modal {
            "modal"
        } else if self.href {
            "href"
        } else {
            "link"
        };

        json!({
            "rowLinkType": link_type,
            "rowLinkTarget": if self.new_tab { "_blank" } else { "_self" },
            "rowLinkMethod": self.method,
        })
    }
}
