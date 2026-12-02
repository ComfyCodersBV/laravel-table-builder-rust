use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

use laravel::db::{self, Condition, Expr, Order, col};
use laravel::model::{IntoEager, Model, ModelList, Relation};

const SORT_ALIAS: &str = "table_builder_related";

pub(crate) type Loading<'rows> = Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'rows>>;

pub(crate) trait RelatedColumns: Send + Sync {
    fn name(&self) -> &str;

    fn condition(&self, column: &str, build: &dyn Fn(Expr) -> Condition) -> Condition;

    fn order(&self, column: &str, descending: bool) -> Order;
}

pub(crate) trait TableRelation<T>: RelatedColumns {
    fn load<'rows>(&'rows self, rows: &'rows mut [T]) -> Loading<'rows>;
}

pub(crate) struct ModelRelation<M, R> {
    name: String,
    relation: R,
    model: PhantomData<fn() -> M>,
}

impl<M, R> ModelRelation<M, R> {
    pub(crate) fn new(name: String, relation: R) -> Self {
        Self {
            name,
            relation,
            model: PhantomData,
        }
    }
}

impl<M, R> RelatedColumns for ModelRelation<M, R>
where
    M: Model,
    R: Relation<M>,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn condition(&self, column: &str, build: &dyn Fn(Expr) -> Condition) -> Condition {
        let table = R::Related::META.table;

        self.relation
            .exists_where(build(col(format!("{table}.{column}"))))
    }

    fn order(&self, column: &str, descending: bool) -> Order {
        let table = R::Related::META.table;
        let key = R::Related::META.key.name();
        let value = col(format!("{SORT_ALIAS}.{column}"));

        let related_value = db::table(format!("{table} as {SORT_ALIAS}"))
            .select([if descending { value.max() } else { value.min() }])
            .filter(self.relation.exists_where(
                col(format!("{table}.{key}")).eq(col(format!("{SORT_ALIAS}.{key}"))),
            ));

        if descending {
            related_value.desc()
        } else {
            related_value.asc()
        }
    }
}

impl<M, R> TableRelation<M> for ModelRelation<M, R>
where
    M: Model,
    R: Relation<M> + IntoEager<M>,
{
    fn load<'rows>(&'rows self, rows: &'rows mut [M]) -> Loading<'rows> {
        rows.load(self.relation)
    }
}
