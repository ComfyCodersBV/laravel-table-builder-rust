use serde::Serialize;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Table,
    Grid,
    Spreadsheet,
}

impl Layout {
    pub(crate) fn from_query(value: &str) -> Option<Self> {
        match value {
            "table" => Some(Self::Table),
            "grid" => Some(Self::Grid),
            "spreadsheet" => Some(Self::Spreadsheet),
            _ => None,
        }
    }
}
