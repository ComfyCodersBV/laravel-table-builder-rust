use std::collections::HashMap;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use laravel::container::{Container, Registrar};
use laravel::db::FromRow;
use laravel::foundation::ServiceProvider;
use laravel::http::middleware::ValidateSignature;
use laravel::http::{Request, Response};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::density::Density;
use crate::endpoint::{
    BulkSubmission, CellSubmission, ReorderSubmission, bulk_action, export, reorder, update_cell,
    update_cells,
};
use crate::search::SearchPlacement;
use crate::table::{DEFAULT_PER_PAGE, DEFAULT_PER_PAGE_OPTIONS};
use crate::{Error, Result, Table, TableRequest};

const DEFAULT_SIGNATURE_TTL: Duration = Duration::from_secs(720 * 60);
const DEFAULT_INLINE_EDIT_BATCH_LIMIT: usize = 500;

type PerformFuture<'a> = Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>>;
type ExportFuture<'a> = Pin<Box<dyn Future<Output = laravel::Result<Response>> + Send + 'a>>;
type CellFuture<'a> =
    Pin<Box<dyn Future<Output = laravel::Result<Map<String, Value>>> + Send + 'a>>;
type CellsFuture<'a> = Pin<Box<dyn Future<Output = laravel::Result<Vec<Value>>> + Send + 'a>>;

pub trait TableDefinition: Sized + Send + Sync + 'static {
    type Row: FromRow + Serialize + Send + Sync + 'static;

    const NAME: &'static str;

    fn table(
        &self,
        request: &Request,
    ) -> impl Future<Output = laravel::Result<Table<Self::Row>>> + Send;

    fn from_signed_parameters(
        parameters: Map<String, Value>,
        request: &Request,
    ) -> impl Future<Output = laravel::Result<Self>> + Send;

    fn signed_parameters(&self) -> Map<String, Value> {
        Map::new()
    }

    fn authorize_edit(
        &self,
        _request: &Request,
        _column: &str,
    ) -> impl Future<Output = bool> + Send {
        std::future::ready(false)
    }

    fn render(&self, request: &Request) -> impl Future<Output = Result<Value>> + Send {
        async move {
            let table = self.table(request).await?;
            let editable_columns = authorized_editable_columns(self, &table, request).await;

            table
                .signed_as(Self::NAME, self.signed_parameters())
                .authorize_edits(editable_columns)
                .render(&TableRequest::from_request(request))
                .await
        }
    }
}

async fn authorized_editable_columns<D: TableDefinition>(
    definition: &D,
    table: &Table<D::Row>,
    request: &Request,
) -> Vec<String> {
    let mut authorized = Vec::new();

    for column in table.editable_column_keys() {
        if definition.authorize_edit(request, &column).await {
            authorized.push(column);
        }
    }

    authorized
}

async fn authorized_for_columns<D: TableDefinition>(
    definition: &D,
    table: &Table<D::Row>,
    request: &Request,
    requested: &[&str],
) -> laravel::Result<Vec<String>> {
    let authorized = authorized_editable_columns(definition, table, request).await;
    let editable = table.editable_column_keys();

    for column in requested {
        if authorized.iter().any(|key| key == column) {
            continue;
        }

        if editable.iter().any(|key| key == column)
            || !definition.authorize_edit(request, column).await
        {
            return Err(laravel::abort_with(403, "This action is unauthorized."));
        }

        return Err(laravel::abort(404));
    }

    Ok(authorized)
}

pub(crate) trait RegisteredTable: Send + Sync {
    fn perform<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
        submission: BulkSubmission,
    ) -> PerformFuture<'a>;

    fn reorder<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
        submission: ReorderSubmission,
    ) -> PerformFuture<'a>;

    fn export<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
    ) -> ExportFuture<'a>;

    fn update_cell<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
        submission: CellSubmission,
    ) -> CellFuture<'a>;

    fn update_cells<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
        changes: Vec<CellSubmission>,
    ) -> CellsFuture<'a>;
}

struct Registered<D>(PhantomData<fn() -> D>);

impl<D: TableDefinition> RegisteredTable for Registered<D> {
    fn perform<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
        submission: BulkSubmission,
    ) -> PerformFuture<'a> {
        Box::pin(async move {
            let definition = D::from_signed_parameters(parameters, request).await?;
            let table = definition.table(request).await?;

            table.perform_bulk_action(submission).await
        })
    }

    fn reorder<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
        submission: ReorderSubmission,
    ) -> PerformFuture<'a> {
        Box::pin(async move {
            let definition = D::from_signed_parameters(parameters, request).await?;
            let table = definition.table(request).await?;

            table.move_row(submission).await
        })
    }

    fn export<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
    ) -> ExportFuture<'a> {
        Box::pin(async move {
            let definition = D::from_signed_parameters(parameters, request).await?;
            let table = definition.table(request).await?;

            table.export_response(&TableRequest::from_request(request))
        })
    }

    fn update_cell<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
        submission: CellSubmission,
    ) -> CellFuture<'a> {
        Box::pin(async move {
            let definition = D::from_signed_parameters(parameters, request).await?;

            let table = definition.table(request).await?;
            let editable_columns =
                authorized_for_columns(&definition, &table, request, &[&submission.column]).await?;

            table
                .signed_as(D::NAME, definition.signed_parameters())
                .authorize_edits(editable_columns)
                .update_cell(submission)
                .await
        })
    }

    fn update_cells<'a>(
        &'a self,
        request: &'a Request,
        parameters: Map<String, Value>,
        changes: Vec<CellSubmission>,
    ) -> CellsFuture<'a> {
        Box::pin(async move {
            let definition = D::from_signed_parameters(parameters, request).await?;
            let table = definition.table(request).await?;
            let requested: Vec<&str> = changes
                .iter()
                .map(|change| change.column.as_str())
                .collect();
            let editable_columns =
                authorized_for_columns(&definition, &table, request, &requested).await?;

            table
                .signed_as(D::NAME, definition.signed_parameters())
                .authorize_edits(editable_columns)
                .update_cells(changes)
                .await
        })
    }
}

#[derive(Clone)]
pub struct TableRegistry {
    tables: Arc<HashMap<&'static str, Arc<dyn RegisteredTable>>>,
    signature_ttl: Option<Duration>,
    default_density: Density,
    default_search_placement: SearchPlacement,
    default_per_page_options: Vec<u64>,
    default_per_page: u64,
    hides_pagination_on_single_page: bool,
    inline_edit_batch_limit: usize,
}

impl TableRegistry {
    pub fn contains(&self, name: &str) -> bool {
        self.tables.contains_key(name)
    }

    pub fn signature_ttl(&self) -> Option<Duration> {
        self.signature_ttl
    }

    pub fn default_density(&self) -> Density {
        self.default_density
    }

    pub fn default_search_placement(&self) -> SearchPlacement {
        self.default_search_placement
    }

    pub fn default_per_page_options(&self) -> &[u64] {
        &self.default_per_page_options
    }

    pub fn default_per_page(&self) -> u64 {
        self.default_per_page
    }

    pub fn hides_pagination_on_single_page(&self) -> bool {
        self.hides_pagination_on_single_page
    }

    pub fn inline_edit_batch_limit(&self) -> usize {
        self.inline_edit_batch_limit
    }

    pub(crate) fn table(&self, name: &str) -> Option<&Arc<dyn RegisteredTable>> {
        self.tables.get(name)
    }
}

#[must_use]
pub struct TableBuilderServiceProvider {
    tables: Vec<(&'static str, Arc<dyn RegisteredTable>)>,
    signature_ttl: Option<Duration>,
    routes: bool,
    default_density: Density,
    default_search_placement: SearchPlacement,
    default_per_page_options: Vec<u64>,
    default_per_page: u64,
    hides_pagination_on_single_page: bool,
    inline_edit_batch_limit: usize,
}

impl Default for TableBuilderServiceProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl TableBuilderServiceProvider {
    pub fn new() -> Self {
        Self {
            tables: Vec::new(),
            signature_ttl: Some(DEFAULT_SIGNATURE_TTL),
            routes: true,
            default_density: Density::Normal,
            default_search_placement: SearchPlacement::Inline,
            default_per_page_options: DEFAULT_PER_PAGE_OPTIONS.to_vec(),
            default_per_page: DEFAULT_PER_PAGE,
            hides_pagination_on_single_page: false,
            inline_edit_batch_limit: DEFAULT_INLINE_EDIT_BATCH_LIMIT,
        }
    }

    pub fn table<D: TableDefinition>(mut self) -> Self {
        self.tables
            .push((D::NAME, Arc::new(Registered::<D>(PhantomData))));
        self
    }

    pub fn signature_ttl(mut self, ttl: Duration) -> Self {
        self.signature_ttl = (!ttl.is_zero()).then_some(ttl);
        self
    }

    pub fn signatures_never_expire(mut self) -> Self {
        self.signature_ttl = None;
        self
    }

    pub fn default_density(mut self, density: Density) -> Self {
        self.default_density = density;
        self
    }

    pub fn default_search_placement(mut self, placement: SearchPlacement) -> Self {
        self.default_search_placement = placement;
        self
    }

    pub fn per_page_options(mut self, options: impl IntoIterator<Item = u64>) -> Self {
        self.default_per_page_options = options.into_iter().collect();
        self
    }

    pub fn default_per_page(mut self, per_page: u64) -> Self {
        self.default_per_page = per_page;
        self
    }

    pub fn hide_pagination_on_single_page(mut self, hide: bool) -> Self {
        self.hides_pagination_on_single_page = hide;
        self
    }

    pub fn inline_edit_batch_limit(mut self, limit: usize) -> Self {
        self.inline_edit_batch_limit = limit.max(1);
        self
    }

    pub fn without_routes(mut self) -> Self {
        self.routes = false;
        self
    }

    fn duplicate_name(&self) -> Option<&'static str> {
        self.tables
            .iter()
            .enumerate()
            .find_map(|(index, (name, _))| {
                self.tables[..index]
                    .iter()
                    .any(|(earlier, _)| earlier == name)
                    .then_some(*name)
            })
    }
}

impl ServiceProvider for TableBuilderServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.instance(TableRegistry {
            tables: Arc::new(
                self.tables
                    .iter()
                    .map(|(name, table)| (*name, Arc::clone(table)))
                    .collect(),
            ),
            signature_ttl: self.signature_ttl,
            default_density: self.default_density,
            default_search_placement: self.default_search_placement,
            default_per_page_options: self.default_per_page_options.clone(),
            default_per_page: self.default_per_page,
            hides_pagination_on_single_page: self.hides_pagination_on_single_page,
            inline_edit_batch_limit: self.inline_edit_batch_limit,
        });

        if self.routes {
            app.routing().web(|route| {
                route
                    .post("/table/bulk-action", bulk_action)
                    .middleware(ValidateSignature);
                route
                    .post("/table/reorder", reorder)
                    .middleware(ValidateSignature);
                route
                    .post("/table/update-cell", update_cell)
                    .middleware(ValidateSignature);
                route
                    .post("/table/update-cells", update_cells)
                    .middleware(ValidateSignature);
                route.get("/table/export", export);
            });
        }
    }

    async fn boot(&self, _app: &Container) -> laravel::Result<()> {
        match self.duplicate_name() {
            Some(name) => Err(Error::Definition(format!(
                "two tables are registered as [{name}]: give each table definition its own NAME"
            ))
            .into()),
            None => Ok(()),
        }
    }
}
