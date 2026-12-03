use serde::Serialize;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[must_use]
pub struct EmptyState {
    title: Option<String>,
    description: Option<String>,
    filtered_title: Option<String>,
    filtered_description: Option<String>,
}

impl EmptyState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn filtered_title(mut self, title: impl Into<String>) -> Self {
        self.filtered_title = Some(title.into());
        self
    }

    pub fn filtered_description(mut self, description: impl Into<String>) -> Self {
        self.filtered_description = Some(description.into());
        self
    }
}
