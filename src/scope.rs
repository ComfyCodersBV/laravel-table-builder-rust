use std::sync::Arc;

use laravel::db::{Condition, Expr, Order, col};

use crate::relation::RelatedColumns;

#[derive(Clone, Default)]
pub(crate) struct ColumnScope {
    model_table: Option<&'static str>,
    model_key: Option<&'static str>,
    relations: Vec<Arc<dyn RelatedColumns>>,
}

impl ColumnScope {
    pub(crate) fn for_model(table: &'static str, key: &'static str) -> Self {
        Self {
            model_table: Some(table),
            model_key: Some(key),
            relations: Vec::new(),
        }
    }

    pub(crate) fn is_model(&self) -> bool {
        self.model_table.is_some()
    }

    pub(crate) fn add_relation(&mut self, relation: Arc<dyn RelatedColumns>) {
        self.relations
            .retain(|existing| existing.name() != relation.name());
        self.relations.push(relation);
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

    pub(crate) fn missing_relation<'column>(&self, column: &'column str) -> Option<&'column str> {
        if !self.is_model() {
            return None;
        }

        let (relation, _) = column.rsplit_once('.')?;

        self.relation(relation).is_none().then_some(relation)
    }

    pub(crate) fn condition(&self, column: &str, build: impl Fn(Expr) -> Condition) -> Condition {
        if let Some((relation, related_column)) = self.related(column) {
            return relation.condition(related_column, &build);
        }

        build(col(self.qualified(column)))
    }

    pub(crate) fn is_related(&self, column: &str) -> bool {
        self.related(column).is_some()
    }

    pub(crate) fn order(&self, column: &str, descending: bool) -> Order {
        if let Some((relation, related_column)) = self.related(column) {
            return relation.order(related_column, descending);
        }

        if descending {
            col(column).desc()
        } else {
            col(column).asc()
        }
    }

    fn related<'column>(
        &self,
        column: &'column str,
    ) -> Option<(&dyn RelatedColumns, &'column str)> {
        let (relation, related_column) = column.rsplit_once('.')?;

        self.relation(relation)
            .map(|relation| (relation, related_column))
    }

    fn relation(&self, name: &str) -> Option<&dyn RelatedColumns> {
        self.relations
            .iter()
            .find(|relation| relation.name() == name)
            .map(Arc::as_ref)
    }
}
