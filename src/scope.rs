use laravel::db::{Condition, Expr, col};

#[derive(Clone, Copy, Default)]
pub(crate) struct ColumnScope {
    model_table: Option<&'static str>,
    model_key: Option<&'static str>,
}

impl ColumnScope {
    pub(crate) fn for_model(table: &'static str, key: &'static str) -> Self {
        Self {
            model_table: Some(table),
            model_key: Some(key),
        }
    }

    pub(crate) fn qualified_model_key(&self) -> Option<String> {
        self.model_key.map(|key| self.qualified(key))
    }

    pub(crate) fn qualified(&self, column: &str) -> String {
        match self.model_table {
            Some(table) if !column.contains('.') => format!("{table}.{column}"),
            _ => column.to_owned(),
        }
    }

    pub(crate) fn condition(&self, column: &str, build: impl Fn(Expr) -> Condition) -> Condition {
        build(col(self.qualified(column)))
    }
}
