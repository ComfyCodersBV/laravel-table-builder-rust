#[must_use]
#[derive(Debug, Clone)]
pub struct Export {
    pub(crate) label: Option<String>,
    pub(crate) filename: Option<String>,
    pub(crate) columns: Option<Vec<(String, Option<String>)>>,
    pub(crate) delimiter: Option<char>,
    pub(crate) decimal_separator: Option<String>,
    pub(crate) url: Option<String>,
    pub(crate) authorized: bool,
}

impl Default for Export {
    fn default() -> Self {
        Self::new()
    }
}

impl Export {
    pub fn new() -> Self {
        Self {
            label: None,
            filename: None,
            columns: None,
            delimiter: None,
            decimal_separator: None,
            url: None,
            authorized: true,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn filename(mut self, filename: impl Into<String>) -> Self {
        self.filename = Some(filename.into());
        self
    }

    pub fn column(mut self, key: impl Into<String>) -> Self {
        self.columns
            .get_or_insert_with(Vec::new)
            .push((key.into(), None));
        self
    }

    pub fn labelled_column(mut self, key: impl Into<String>, label: impl Into<String>) -> Self {
        self.columns
            .get_or_insert_with(Vec::new)
            .push((key.into(), Some(label.into())));
        self
    }

    pub fn columns(self, keys: impl IntoIterator<Item = impl Into<String>>) -> Self {
        keys.into_iter().fold(self, Self::column)
    }

    pub fn delimiter(mut self, delimiter: char) -> Self {
        self.delimiter = Some(delimiter);
        self
    }

    pub fn decimal_separator(mut self, separator: impl Into<String>) -> Self {
        self.decimal_separator = Some(separator.into());
        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    pub fn authorize(mut self, authorized: bool) -> Self {
        self.authorized = authorized;
        self
    }
}
