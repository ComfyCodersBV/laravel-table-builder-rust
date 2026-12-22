use std::sync::Arc;
use std::time::Duration;

use laravel::db::{self, Builder, Condition, FromRow, Values, col};
use laravel::http::{Download, IntoResponse, Response};
use laravel::model::{IntoEager, Model, Relation};
use laravel::routing::RouteHandler;
use laravel::str::Str;
use laravel::stream::{self as stream, StreamExt};
use laravel::time::tz::TimeZone;
use laravel::validation::InvalidInput;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::bulk_action::{BulkAction, BulkSelection};
use crate::column::{Breakpoint, Column, Format};
use crate::csv::{BYTE_ORDER_MARK, CsvWriter};
use crate::definition::TableRegistry;
use crate::density::Density;
use crate::dotted;
use crate::editable::Editable;
use crate::empty_state::EmptyState;
use crate::endpoint::{
    self, BulkSubmission, CellSubmission, ReorderSubmission, decode_text, encode_parameters,
    encode_text,
};
use crate::export::Export;
use crate::filter::{Filter, php_object};
use crate::html::escape;
use crate::layout::Layout;
use crate::relation::{ModelRelation, RelatedColumns, TableRelation};
use crate::reorder::{Reorder, StoredKey, StoredPosition, sort_by_position};
use crate::row_action::{Method, RowAction};
use crate::row_class::RowClass;
use crate::row_link::RowLink;
use crate::scope::ColumnScope;
use crate::search::{PHP_TRIMMED_CHARACTERS, SearchInput, SearchPlacement};
use crate::search_syntax::{self, ParsedSearch, TokenScope};
use crate::total::{self, Total};
use crate::translations::{translation, translations};
use crate::{Error, Result, TableRequest};

type RowClassCallback<T> = Arc<dyn Fn(&T) -> RowClass + Send + Sync>;
type SelectionPresetCallback<T> = Arc<dyn Fn(&T) -> bool + Send + Sync>;

pub const SCHEMA_VERSION: &str = "1.21";

const DEFAULT_NAME: &str = "default";
const DEFAULT_EXPORT_NAME: &str = "export";
const CSV_CONTENT_TYPE: &str = "text/csv; charset=UTF-8";
const GLOBAL_SEARCH_KEY: &str = "global";
const DEFAULT_TOGGLE_LAYOUTS: [Layout; 2] = [Layout::Table, Layout::Grid];
pub(crate) const DEFAULT_PER_PAGE: u64 = 25;
pub(crate) const DEFAULT_PER_PAGE_OPTIONS: [u64; 4] = [10, 25, 50, 100];
const BULK_ACTION_CHUNK_SIZE: u64 = 1000;
const EXPORT_CHUNK_SIZE: u64 = 1000;
const UNSIGNED_QUERY_KEYS: [&str; 6] =
    ["signature", "expires", "table", "params", "action", "slug"];

#[must_use]
pub struct Table<T> {
    source: Source<T>,
    name: String,
    query_prefix: Option<String>,
    filter_query_key: Option<String>,
    columns: Vec<Column<T>>,
    filters: Vec<Filter>,
    search_inputs: Vec<SearchInput>,
    default_sort: String,
    per_page_options: Option<Vec<u64>>,
    pagination: Paging,
    row_key: String,
    totals: Vec<Total<T>>,
    totals_label: Option<String>,
    row_actions: Vec<RowAction<T>>,
    row_actions_icon_only: bool,
    default_row_action_icons: Vec<(String, String)>,
    bulk_actions: Vec<BulkAction<T>>,
    bulk_actions_always_visible: bool,
    selection_noun: Option<(String, String)>,
    selection_presets: Vec<(String, Option<String>, SelectionPresetCallback<T>)>,
    export: Option<Export>,
    reorder: Option<Reorder>,
    editable_columns: Vec<String>,
    signed: Option<SignedTable>,
    scope: ColumnScope,
    relations: Vec<Arc<dyn TableRelation<T>>>,
    layout: Layout,
    layout_toggle: bool,
    toggle_layouts: Vec<Layout>,
    grid_below: Option<Breakpoint>,
    sticky_first_column: bool,
    density: Option<Density>,
    search_placement: Option<SearchPlacement>,
    global_search_label: Option<String>,
    global_search_syntax: bool,
    poll_interval: Option<u64>,
    empty_state: EmptyState,
    row_class: Option<RowClassCallback<T>>,
    row_link: Option<RowLink<T>>,
    cell_class: String,
    head_class: String,
    column_toggle: bool,
}

enum Source<T> {
    Query(Box<Builder>),
    Rows(Rows<T>),
}

struct Rows<T> {
    items: Vec<T>,
    clone_row: fn(&T) -> T,
}

struct SignedTable {
    name: String,
    parameters: Map<String, Value>,
}

#[derive(Debug, Clone, Copy)]
enum Paging {
    Disabled,
    PerPage(u64),
    ConfiguredDefault,
}

struct Pagination<T> {
    items: Vec<T>,
    props: Value,
}

impl<M> Table<M>
where
    M: Model + Serialize,
{
    pub fn for_model(query: db::Builder<M>) -> Self {
        let table = M::META.table;
        let mut model_table = Self::for_query(query.select_column(col(format!("{table}.*"))));

        model_table.row_key = M::META.key.name().to_owned();
        model_table.scope = ColumnScope::for_model(table, M::META.key.name());
        model_table
    }

    pub fn relation<R>(mut self, name: impl Into<String>, relation: R) -> Self
    where
        R: Relation<M> + IntoEager<M>,
    {
        let relation = Arc::new(ModelRelation::new(name.into(), relation));

        self.relations
            .retain(|existing| existing.name() != relation.name());
        self.relations.push(relation.clone());
        self.scope.add_relation(relation);
        self
    }
}

impl<T> Table<T>
where
    T: FromRow + Serialize + Send + 'static,
{
    pub fn for_query(query: Builder) -> Self {
        Self::from_source(Source::Query(Box::new(query)))
    }

    pub fn for_rows(rows: impl IntoIterator<Item = T>) -> Self
    where
        T: Clone,
    {
        Self::from_source(Source::Rows(Rows {
            items: rows.into_iter().collect(),
            clone_row: T::clone,
        }))
    }

    fn from_source(source: Source<T>) -> Self {
        Self {
            source,
            name: DEFAULT_NAME.to_owned(),
            query_prefix: None,
            filter_query_key: None,
            columns: Vec::new(),
            filters: Vec::new(),
            search_inputs: Vec::new(),
            default_sort: String::new(),
            per_page_options: None,
            pagination: Paging::Disabled,
            row_key: "id".to_owned(),
            totals: Vec::new(),
            totals_label: None,
            row_actions: Vec::new(),
            row_actions_icon_only: false,
            default_row_action_icons: Vec::new(),
            bulk_actions: Vec::new(),
            bulk_actions_always_visible: false,
            selection_noun: None,
            selection_presets: Vec::new(),
            export: None,
            reorder: None,
            editable_columns: Vec::new(),
            signed: None,
            scope: ColumnScope::default(),
            relations: Vec::new(),
            layout: Layout::Table,
            layout_toggle: false,
            toggle_layouts: DEFAULT_TOGGLE_LAYOUTS.to_vec(),
            grid_below: None,
            sticky_first_column: false,
            density: None,
            search_placement: None,
            global_search_label: None,
            global_search_syntax: false,
            poll_interval: None,
            empty_state: EmptyState::new(),
            row_class: None,
            row_link: None,
            cell_class: String::new(),
            head_class: String::new(),
            column_toggle: true,
        }
    }

    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn query_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.query_prefix = Some(prefix.into());
        self
    }

    pub fn filter_query_key(mut self, key: impl Into<String>) -> Self {
        self.filter_query_key = Some(key.into());
        self
    }

    pub fn row_key(mut self, key: impl Into<String>) -> Self {
        self.row_key = key.into();
        self
    }

    pub fn column(mut self, column: Column<T>) -> Self {
        self.columns.retain(|existing| existing.key != column.key);

        if column.searchable {
            let search = SearchInput::new(&column.key, [&column.key])
                .label(&column.label)
                .normalize_with(column.normalize_search.clone());
            self = self.search_input(search);
        }

        self.columns.push(column);
        self
    }

    pub fn filter(mut self, filter: Filter) -> Self {
        self.filters.retain(|existing| existing.key != filter.key);
        self.filters.push(filter);
        self
    }

    pub fn search_input(mut self, search: SearchInput) -> Self {
        self.search_inputs
            .retain(|existing| existing.key != search.key);
        self.search_inputs.push(search);
        self
    }

    pub fn with_global_search(self, columns: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let search = self.global_search_input(columns);

        self.search_input(search)
    }

    pub fn with_normalized_global_search(
        self,
        columns: impl IntoIterator<Item = impl Into<String>>,
        normalize: impl Fn(&str) -> String + Send + Sync + 'static,
    ) -> Self {
        let search = self.global_search_input(columns).normalize(normalize);

        self.search_input(search)
    }

    pub fn global_search_label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        let label = Self::usable_global_search_label(&label);

        for search in self
            .search_inputs
            .iter_mut()
            .filter(|search| search.key == GLOBAL_SEARCH_KEY)
        {
            *search = search.clone().label(label.clone());
        }

        self.global_search_label = Some(label);
        self
    }

    pub fn global_search_syntax(mut self, enabled: bool) -> Self {
        for search in self
            .search_inputs
            .iter_mut()
            .filter(|search| search.key == GLOBAL_SEARCH_KEY)
        {
            search.syntax = enabled;
        }

        self.global_search_syntax = enabled;
        self
    }

    fn usable_global_search_label(label: &str) -> String {
        if label.is_empty() || label == "0" {
            return Self::default_global_search_label();
        }

        label.to_owned()
    }

    fn default_global_search_label() -> String {
        let search = translations()["search"]
            .as_str()
            .unwrap_or_default()
            .to_owned();

        format!("{search}...")
    }

    fn global_search_input(
        &self,
        columns: impl IntoIterator<Item = impl Into<String>>,
    ) -> SearchInput {
        let label = self
            .global_search_label
            .clone()
            .unwrap_or_else(Self::default_global_search_label);

        SearchInput::new(GLOBAL_SEARCH_KEY, columns)
            .label(label)
            .with_syntax(self.global_search_syntax)
    }

    fn parsed_search(
        &self,
        search_values: &[Option<String>],
        display_timezones: &[Option<TimeZone>],
    ) -> Option<ParsedSearch> {
        let value = self
            .search_inputs
            .iter()
            .zip(search_values)
            .find(|(search, _)| search.key == GLOBAL_SEARCH_KEY && search.syntax)
            .and_then(|(_, value)| value.as_deref())
            .filter(|value| !value.trim_matches(PHP_TRIMMED_CHARACTERS).is_empty())?;

        Some(search_syntax::resolve(
            value,
            &self.filters,
            display_timezones,
        ))
    }

    fn search_syntax_props(&self, search: Option<&ParsedSearch>) -> Value {
        if !self
            .search_inputs
            .iter()
            .any(|input| input.key == GLOBAL_SEARCH_KEY && input.syntax)
        {
            return Value::Null;
        }

        search_syntax::props(&self.filters, search)
    }

    fn search_term(
        search: &SearchInput,
        value: Option<&str>,
        parsed: Option<&ParsedSearch>,
    ) -> Option<String> {
        let value = value?;

        if !search.syntax {
            return search.term(value);
        }

        search.free_text_term(value, &parsed?.free_text)
    }

    pub fn total(mut self, total: Total<T>) -> Self {
        match self
            .totals
            .iter_mut()
            .find(|existing| existing.key == total.key)
        {
            Some(existing) => *existing = total,
            None => self.totals.push(total),
        }

        self
    }

    pub fn row_action(mut self, action: RowAction<T>) -> Self {
        match self
            .row_actions
            .iter_mut()
            .find(|existing| existing.key == action.key)
        {
            Some(existing) => *existing = action,
            None => self.row_actions.push(action),
        }

        self
    }

    pub fn row_actions_icon_only(mut self, icon_only: bool) -> Self {
        self.row_actions_icon_only = icon_only;
        self
    }

    pub fn default_row_action_icons(
        mut self,
        icons: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        self.default_row_action_icons = icons
            .into_iter()
            .map(|(key, icon)| (key.into(), icon.into()))
            .collect();
        self
    }

    pub fn bulk_action(mut self, action: BulkAction<T>) -> Self {
        self.bulk_actions.push(action);
        self
    }

    pub fn bulk_actions_always_visible(mut self, always_visible: bool) -> Self {
        self.bulk_actions_always_visible = always_visible;
        self
    }

    pub fn selection_noun(
        mut self,
        singular: impl Into<String>,
        plural: impl Into<String>,
    ) -> Self {
        self.selection_noun = Some((singular.into(), plural.into()));
        self
    }

    pub fn selection_preset(
        mut self,
        label: impl Into<String>,
        matches: impl Fn(&T) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.selection_presets
            .push((label.into(), None, Arc::new(matches)));
        self
    }

    pub fn selection_preset_with_icon(
        mut self,
        label: impl Into<String>,
        icon: impl Into<String>,
        matches: impl Fn(&T) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.selection_presets
            .push((label.into(), Some(icon.into()), Arc::new(matches)));
        self
    }

    pub fn exportable(mut self, export: Export) -> Self {
        self.export = Some(export);
        self
    }

    pub fn reorderable(mut self, reorder: Reorder) -> Self {
        self.reorder = Some(reorder);
        self
    }

    pub fn layout(mut self, layout: Layout) -> Self {
        self.layout = layout;
        self
    }

    pub fn grid(self) -> Self {
        self.layout(Layout::Grid)
    }

    pub fn spreadsheet(self) -> Self {
        self.layout(Layout::Spreadsheet)
    }

    pub fn layout_toggle(mut self, enabled: bool) -> Self {
        self.layout_toggle = enabled;
        self.toggle_layouts = DEFAULT_TOGGLE_LAYOUTS.to_vec();
        self
    }

    pub fn layout_toggle_between(mut self, layouts: impl IntoIterator<Item = Layout>) -> Self {
        let mut unique: Vec<Layout> = Vec::new();

        for layout in layouts {
            if !unique.contains(&layout) {
                unique.push(layout);
            }
        }

        self.layout_toggle = true;
        self.toggle_layouts = unique;
        self
    }

    pub fn grid_below(mut self, breakpoint: impl Into<Option<Breakpoint>>) -> Self {
        self.grid_below = breakpoint.into();
        self
    }

    pub fn sticky_first_column(mut self, enabled: bool) -> Self {
        self.sticky_first_column = enabled;
        self
    }

    fn offered_layouts(&self) -> Vec<Layout> {
        if self.toggle_layouts.contains(&self.layout) {
            return self.toggle_layouts.clone();
        }

        std::iter::once(self.layout)
            .chain(self.toggle_layouts.iter().copied())
            .collect()
    }

    fn validate_layouts(&self) -> Result<()> {
        if self.toggle_layouts.len() < 2 {
            return Err(Error::Definition(
                "the layout toggle needs at least two layouts".to_owned(),
            ));
        }

        Ok(())
    }

    pub fn density(mut self, density: Density) -> Self {
        self.density = Some(density);
        self
    }

    pub fn search_placement(mut self, placement: SearchPlacement) -> Self {
        self.search_placement = Some(placement);
        self
    }

    pub fn poll(mut self, seconds: u64) -> Self {
        self.poll_interval = Some(seconds);
        self
    }

    pub fn empty_state(mut self, empty_state: EmptyState) -> Self {
        self.empty_state = empty_state;
        self
    }

    pub fn row_class<R: Into<RowClass>>(
        mut self,
        row_class: impl Fn(&T) -> R + Send + Sync + 'static,
    ) -> Self {
        self.row_class = Some(Arc::new(move |row| row_class(row).into()));
        self
    }

    pub fn row_link(mut self, row_link: RowLink<T>) -> Self {
        self.row_link = Some(row_link);
        self
    }

    pub fn cell_class(mut self, class: impl Into<String>) -> Self {
        self.cell_class = class.into();
        self
    }

    pub fn head_class(mut self, class: impl Into<String>) -> Self {
        self.head_class = class.into();
        self
    }

    pub fn column_toggle(mut self, enabled: bool) -> Self {
        self.column_toggle = enabled;
        self
    }

    pub fn without_column_toggle(self) -> Self {
        self.column_toggle(false)
    }

    pub(crate) fn signed_as(mut self, name: &str, parameters: Map<String, Value>) -> Self {
        self.signed = Some(SignedTable {
            name: name.to_owned(),
            parameters,
        });
        self
    }

    pub fn totals_label(mut self, label: impl Into<String>) -> Self {
        self.totals_label = Some(label.into());
        self
    }

    pub fn default_sort(mut self, sort: impl Into<String>) -> Self {
        self.default_sort = sort.into();
        self
    }

    pub fn default_sort_desc(self, sort: &str) -> Self {
        self.default_sort(format!("-{}", sort.trim_start_matches('-')))
    }

    pub fn per_page_options(mut self, options: impl IntoIterator<Item = u64>) -> Self {
        self.per_page_options = Some(options.into_iter().collect());
        self
    }

    pub fn paginate(mut self, per_page: u64) -> Self {
        self.pagination = Paging::PerPage(per_page);
        self
    }

    pub fn paginate_with_default(mut self) -> Self {
        self.pagination = Paging::ConfiguredDefault;
        self
    }

    pub fn query_key(&self, key: &str) -> String {
        if key == "filter"
            && let Some(filter_key) = &self.filter_query_key
        {
            return filter_key.clone();
        }

        let prefix = self.query_prefix.clone().unwrap_or_else(|| {
            if self.name == DEFAULT_NAME {
                String::new()
            } else {
                self.name.clone()
            }
        });

        if prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{prefix}_{key}")
        }
    }

    pub async fn render(&self, request: &TableRequest) -> Result<Value> {
        self.filters.iter().try_for_each(Filter::validate_options)?;

        let display_timezones = self
            .filters
            .iter()
            .map(Filter::validated_timezone)
            .collect::<Result<Vec<_>>>()?;

        self.totals.iter().try_for_each(Total::validate)?;
        self.row_actions.iter().try_for_each(RowAction::validate)?;
        self.validate_relations()?;
        self.validate_poll_interval()?;
        self.row_link.as_ref().map_or(Ok(()), RowLink::validate)?;
        self.validate_editables()?;
        self.validate_layouts()?;

        let bulk_actions = self.bulk_action_props(request).await?;
        let export = self.export_props().await?;
        let reorder = self.reorder_props().await?;
        let inline_edit = self.inline_edit_props().await?;
        let registry = laravel::resolve::<TableRegistry>().await.ok();
        let density = self
            .density
            .or_else(|| registry.as_ref().map(|registry| registry.default_density()))
            .unwrap_or_default();
        let search_placement = self
            .search_placement
            .or_else(|| {
                registry
                    .as_ref()
                    .map(|registry| registry.default_search_placement())
            })
            .unwrap_or_default();

        let default_per_page_options = registry.as_ref().map_or_else(
            || DEFAULT_PER_PAGE_OPTIONS.to_vec(),
            |registry| registry.default_per_page_options().to_vec(),
        );
        let configured_per_page_options = self
            .per_page_options
            .clone()
            .unwrap_or(default_per_page_options);

        let default_per_page = registry
            .as_ref()
            .map_or(DEFAULT_PER_PAGE, |registry| registry.default_per_page());

        let hides_pagination_on_single_page = registry
            .as_ref()
            .is_some_and(|registry| registry.hides_pagination_on_single_page());

        let (filter_values, search_values) = self.requested_values(request);
        let parsed_search = self.parsed_search(&search_values, &display_timezones);

        let sort = self.applied_sort(request.text(&self.query_key("sort")));

        let (mut rows, pagination, per_page_options, query) = match &self.source {
            Source::Query(base) => {
                let query = self.filtered_query(
                    base,
                    sort,
                    &filter_values,
                    &display_timezones,
                    &search_values,
                    parsed_search.as_ref(),
                );
                let (rows, pagination, options) = self
                    .load_page(
                        &query,
                        request,
                        &configured_per_page_options,
                        default_per_page,
                    )
                    .await?;

                (rows, pagination, options, Some(query))
            }
            Source::Rows(source) => {
                self.validate_unpaginated()?;

                (
                    self.searched_rows(source, &search_values, parsed_search.as_ref())?,
                    Value::Null,
                    configured_per_page_options.clone(),
                    None,
                )
            }
        };

        self.load_relations(&mut rows).await?;

        let totals = total::resolve(
            &self.totals,
            self.totals_label.as_deref(),
            query.as_ref(),
            &rows,
        )
        .await?;

        let data = rows
            .iter()
            .map(|row| self.transform_row(row))
            .collect::<Result<Vec<Value>>>()?;

        let row_actions = self.resolve_row_actions(&rows, &data);
        let column_links = self.resolve_column_links(&rows);
        let row_links: Vec<Value> = self
            .row_link
            .as_ref()
            .map(|row_link| rows.iter().map(|row| row_link.url_for(row)).collect())
            .unwrap_or_default();
        let row_link = self.row_link.as_ref().map_or_else(
            || json!({"rowLinkType": "", "rowLinkTarget": "_self", "rowLinkMethod": "get"}),
            RowLink::props,
        );

        let visible_columns = request.texts(&self.query_key("columns"));

        let mut props = json!({
            "schemaVersion": SCHEMA_VERSION,
            "name": self.name,
            "data": data,
            "columns": self.columns.iter().map(|column| {
                let sorted = if sort == column.key {
                    Some("asc")
                } else if sort.strip_prefix('-') == Some(column.key.as_str()) {
                    Some("desc")
                } else {
                    None
                };

                let hidden = if !visible_columns.is_empty() && column.can_be_hidden.unwrap_or(true) {
                    !visible_columns.contains(&column.key)
                } else {
                    column.hidden
                };

                column.props(sorted, hidden)
            }).collect::<Vec<_>>(),
            "pagination": pagination,
            "filters": self.filters.iter().zip(&filter_values).map(|(filter, value)| filter.props(value.as_deref())).collect::<Vec<_>>(),
            "searchInputs": php_object(self.search_inputs.iter().zip(&search_values).map(|(search, value)| (search.key.clone(), search.props(value.as_deref()))).collect::<Map<_, _>>()),
            "searchPlacement": search_placement,
            "searchSyntax": self.search_syntax_props(parsed_search.as_ref()),
            "perPageOptions": per_page_options,
            "hidesPaginationOnSinglePage": hides_pagination_on_single_page,
            "defaultSort": self.default_sort,
            "bulkActions": bulk_actions,
            "bulkActionsAlwaysVisible": self.bulk_actions_always_visible,
            "selectionNoun": self.selection_noun.as_ref().map(|(singular, plural)| json!({"singular": singular, "plural": plural})),
            "selectionPresets": self.selection_presets.iter().enumerate().map(|(key, (label, icon, _))| json!({"key": key.to_string(), "label": label, "icon": icon})).collect::<Vec<_>>(),
            "rowLinks": row_links,
            "rowLinkType": row_link["rowLinkType"],
            "rowLinkTarget": row_link["rowLinkTarget"],
            "rowLinkMethod": row_link["rowLinkMethod"],
            "columnLinks": column_links,
            "cellClass": self.cell_class,
            "headClass": self.head_class,
            "density": density,
            "rowActions": row_actions,
            "emptyState": self.empty_state,
            "rowKey": self.row_key,
            "reorder": reorder,
            "inlineEdit": inline_edit,
            "queryKeys": {
                "sort": self.query_key("sort"),
                "filter": self.query_key("filter"),
                "page": self.query_key("page"),
                "perPage": self.query_key("perPage"),
                "columns": self.query_key("columns"),
                "layout": self.query_key("layout"),
            },
            "totals": totals,
            "export": export,
            "columnToggle": self.column_toggle && self.columns.iter().any(|column| column.can_be_hidden.unwrap_or(true)),
            "layout": self.current_layout(request),
            "defaultLayout": self.layout,
            "layoutToggle": self.layout_toggle,
            "layouts": if self.layout_toggle { self.offered_layouts() } else { Vec::new() },
            "gridBelow": self.grid_below,
            "stickyFirstColumn": self.sticky_first_column,
        });

        if let (Some(seconds), Value::Object(object)) = (self.poll_interval, &mut props) {
            object.insert("poll".to_owned(), Value::from(seconds));
        }

        Ok(props)
    }

    async fn load_page(
        &self,
        query: &Builder,
        request: &TableRequest,
        configured_options: &[u64],
        default_per_page: u64,
    ) -> Result<(Vec<T>, Value, Vec<u64>)> {
        let configured = match self.pagination {
            Paging::Disabled => None,
            Paging::PerPage(per_page) if per_page != 0 => Some(per_page),
            Paging::PerPage(_) | Paging::ConfiguredDefault => Some(default_per_page),
        };

        let Some(per_page) = configured else {
            return Ok((
                query.get::<T>().await?,
                Value::Null,
                configured_options.to_vec(),
            ));
        };

        let (options, per_page) = self.resolve_per_page(configured_options, per_page, request);
        let page = self.paginate_query(query, per_page, request).await?;

        Ok((page.items, page.props, options))
    }

    fn validate_unpaginated(&self) -> Result<()> {
        if matches!(self.pagination, Paging::Disabled) {
            return Ok(());
        }

        Err(Error::Definition(
            "a table built from rows cannot be paginated, as PHP throws a PaginationException for a collection".to_owned(),
        ))
    }

    fn searched_rows(
        &self,
        source: &Rows<T>,
        search_values: &[Option<String>],
        parsed_search: Option<&ParsedSearch>,
    ) -> Result<Vec<T>> {
        let searches: Vec<(&SearchInput, String)> = self
            .search_inputs
            .iter()
            .zip(search_values)
            .filter_map(|(search, value)| {
                Self::search_term(search, value.as_deref(), parsed_search)
                    .map(|term| (search, term.to_ascii_lowercase()))
            })
            .collect();

        if searches.is_empty() {
            return Ok(source.items.iter().map(source.clone_row).collect());
        }

        let mut matching = Vec::new();

        for row in &source.items {
            let item = serde_json::to_value(row)?;

            if searches
                .iter()
                .all(|(search, term)| search.matches(&item, term))
            {
                matching.push((source.clone_row)(row));
            }
        }

        Ok(matching)
    }

    fn validate_poll_interval(&self) -> Result<()> {
        if self.poll_interval == Some(0) {
            return Err(Error::Definition(
                "the poll interval must be at least one second".to_owned(),
            ));
        }

        Ok(())
    }

    fn current_layout(&self, request: &TableRequest) -> Layout {
        if !self.layout_toggle {
            return self.layout;
        }

        request
            .text(&self.query_key("layout"))
            .and_then(Layout::from_query)
            .filter(|layout| self.offered_layouts().contains(layout))
            .unwrap_or(self.layout)
    }

    fn validate_relations(&self) -> Result<()> {
        let columns = self
            .columns
            .iter()
            .map(|column| column.key.as_str())
            .chain(self.search_inputs.iter().flat_map(SearchInput::columns))
            .chain(self.filters.iter().filter_map(Filter::matched_column));

        for column in columns {
            if let Some(relation) = self.scope.missing_relation(column) {
                return Err(Error::Definition(format!(
                    "the column [{column}] needs the relation [{relation}], add it with Table::relation"
                )));
            }
        }

        Ok(())
    }

    async fn load_relations(&self, rows: &mut [T]) -> laravel::Result<()> {
        for relation in &self.relations {
            relation.load(rows).await?;
        }

        Ok(())
    }

    fn requested_values(
        &self,
        request: &TableRequest,
    ) -> (Vec<Option<String>>, Vec<Option<String>>) {
        let requested_filters = request.object(&self.query_key("filter"));

        let filter_values = self
            .filters
            .iter()
            .map(|filter| filter.value(requested_filters))
            .collect();

        let search_values = self
            .search_inputs
            .iter()
            .map(|search| search.value(requested_filters))
            .collect();

        (filter_values, search_values)
    }

    async fn bulk_action_props(&self, request: &TableRequest) -> Result<Vec<Value>> {
        if self.bulk_actions.is_empty() {
            return Ok(Vec::new());
        }

        let Some(signed) = &self.signed else {
            return Err(Error::Definition(
                "a table with bulk actions must be rendered through its TableDefinition".to_owned(),
            ));
        };

        let signature_ttl = registered_signature_ttl(signed, "bulk actions").await?;

        self.bulk_actions
            .iter()
            .enumerate()
            .filter(|(_, action)| action.authorized)
            .map(|(key, action)| {
                let url = bulk_action_url(request, key, &action.slug(), signed, signature_ttl)?;

                Ok(action.props(key, url, &signed.name, &signed.parameters))
            })
            .collect()
    }

    async fn export_props(&self) -> Result<Value> {
        let Some(export) = self.export.as_ref().filter(|export| export.authorized) else {
            return Ok(Value::Null);
        };

        let label = export
            .label
            .clone()
            .unwrap_or_else(|| translation("export", "button").to_owned());

        let url = match (&export.url, &self.signed) {
            (Some(url), _) => Some(url.clone()),
            (None, None) => None,
            (None, Some(signed)) => {
                let signature_ttl = registered_signature_ttl(signed, "exports").await?;

                Some(signed_table_url(
                    endpoint::export,
                    signed,
                    signature_ttl,
                    "export",
                )?)
            }
        };

        Ok(json!({
            "label": label,
            "url": url,
        }))
    }

    async fn reorder_props(&self) -> Result<Value> {
        let Some(reorder) = self.reorder.as_ref().filter(|reorder| reorder.authorized) else {
            return Ok(Value::Null);
        };

        let url = match (&reorder.url, &self.signed) {
            (Some(url), _) => Some(url.clone()),
            (None, None) => None,
            (None, Some(signed)) => {
                let signature_ttl = registered_signature_ttl(signed, "reorderable tables").await?;

                Some(signed_table_url(
                    endpoint::reorder,
                    signed,
                    signature_ttl,
                    "reorder",
                )?)
            }
        };

        Ok(json!({
            "column": reorder.column,
            "key": self.row_key,
            "url": url,
        }))
    }

    pub(crate) fn editable_column_keys(&self) -> Vec<String> {
        self.columns
            .iter()
            .filter(|column| column.editable.is_some())
            .map(|column| column.key.clone())
            .collect()
    }

    pub(crate) fn authorize_edits(mut self, columns: Vec<String>) -> Self {
        self.editable_columns = columns;
        self
    }

    fn validate_editables(&self) -> Result<()> {
        self.columns.iter().try_for_each(|column| {
            column
                .editable
                .as_ref()
                .map_or(Ok(()), |editable| editable.validate(&column.key))
        })
    }

    fn authorized_editable_columns(&self) -> Vec<(&Column<T>, &Editable<T>)> {
        if !matches!(self.source, Source::Query(_)) || self.signed.is_none() {
            return Vec::new();
        }

        self.columns
            .iter()
            .filter(|column| self.editable_columns.contains(&column.key))
            .filter_map(|column| column.editable.as_ref().map(|editable| (column, editable)))
            .collect()
    }

    async fn inline_edit_props(&self) -> Result<Value> {
        let (Some(signed), false) = (&self.signed, self.authorized_editable_columns().is_empty())
        else {
            return Ok(Value::Null);
        };

        let registry = registered_table(signed, "editable tables").await?;
        let signature_ttl = registry.signature_ttl();

        Ok(json!({
            "url": signed_table_url(endpoint::update_cell, signed, signature_ttl, "inline edit")?,
            "batchUrl": signed_table_url(endpoint::update_cells, signed, signature_ttl, "inline edit")?,
            "batchLimit": registry.inline_edit_batch_limit(),
        }))
    }

    fn editable_cells(&self, item: &Value, row: &T) -> Result<Option<Value>> {
        let columns = self.authorized_editable_columns();

        if columns.is_empty() {
            return Ok(None);
        }

        if item.get("__editable").is_some() {
            return Err(Error::Definition(
                "a row already has a [__editable] value, which an editable column would overwrite: rename that column or alias it in the query".to_owned(),
            ));
        }

        let cells: Map<String, Value> = columns
            .into_iter()
            .filter(|(_, editable)| editable.allows(row))
            .map(|(column, _)| {
                (
                    column.key.clone(),
                    dotted::get(item, &column.key)
                        .cloned()
                        .unwrap_or(Value::Null),
                )
            })
            .collect();

        Ok((!cells.is_empty()).then_some(Value::Object(cells)))
    }

    pub(crate) async fn update_cell(
        &self,
        submission: CellSubmission,
    ) -> laravel::Result<Map<String, Value>> {
        let column = self
            .columns
            .iter()
            .find(|column| column.key == submission.column && column.editable.is_some())
            .ok_or_else(|| laravel::abort(404))?;

        let Source::Query(base) = &self.source else {
            return Err(into_laravel_error(Error::Definition(
                "cells can only be edited on a table that is built from a query".to_owned(),
            )));
        };

        self.validate_editables().map_err(into_laravel_error)?;
        self.validate_relations().map_err(into_laravel_error)?;

        let key = self
            .typed_key(base, &submission.id)
            .await?
            .ok_or_else(|| laravel::abort(404))?;

        let row = self.find_row(base, &key).await?;

        let value = self
            .prepare_value(column, row.as_ref(), &submission.value)
            .map_err(|refusal| refusal.into_error("value"))?;

        let row = row.ok_or_else(|| laravel::abort(404))?;
        let copy = self.saved_copy(base, column, &key).await?;
        let stored = self
            .store_cell(base, column, &key, row, value.clone())
            .await?;
        let fresh = self.find_row(base, &key).await?;

        self.cell_result(
            column,
            &key,
            fresh.as_ref(),
            stored.as_ref().or(copy.as_ref()),
            value,
        )
        .map_err(into_laravel_error)
    }

    pub(crate) async fn update_cells(
        &self,
        changes: Vec<CellSubmission>,
    ) -> laravel::Result<Vec<Value>> {
        let columns = changes
            .iter()
            .map(|change| {
                self.columns
                    .iter()
                    .find(|column| column.key == change.column && column.editable.is_some())
                    .ok_or_else(|| laravel::abort(404))
            })
            .collect::<laravel::Result<Vec<&Column<T>>>>()?;

        let Source::Query(base) = &self.source else {
            return Err(into_laravel_error(Error::Definition(
                "cells can only be edited on a table that is built from a query".to_owned(),
            )));
        };

        self.validate_editables().map_err(into_laravel_error)?;
        self.validate_relations().map_err(into_laravel_error)?;

        let keys = self.typed_keys(base, &changes).await?;
        let present: Vec<Value> = keys.iter().flatten().cloned().collect();
        let rows = self.find_rows(base, &present).await?;

        let mut prepared = Vec::new();
        let mut errors = InvalidInput::new();

        for (index, ((change, column), key)) in changes.iter().zip(&columns).zip(&keys).enumerate()
        {
            let row = key.as_ref().and_then(|key| self.row_in(&rows, key));

            match self.prepare_value(column, row, &change.value) {
                Ok(value) => prepared.push(value),
                Err(refusal) => refusal.add_to(&mut errors, &format!("changes.{index}.value")),
            }
        }

        if !errors.is_empty() {
            return Err(errors.into());
        }

        let keys = present;
        let saved_keys: Vec<Value> = columns
            .iter()
            .zip(&keys)
            .filter(|(column, _)| saves_itself(column))
            .map(|(_, key)| key.clone())
            .collect();
        let mut copies = self.find_rows(base, &saved_keys).await?;

        db::transaction(async |_| {
            for ((column, key), value) in columns.iter().zip(&keys).zip(&prepared) {
                if !saves_itself(column) {
                    self.update_column(base, column, key, self.row_in(&rows, key), value.clone())
                        .await?;
                    continue;
                }

                let copy = self
                    .take_row(base, &mut copies, key)
                    .await?
                    .ok_or_else(|| laravel::abort(404))?;

                self.store_cell(base, column, key, copy, value.clone())
                    .await?;
            }

            let fresh = self.find_rows(base, &keys).await?;
            let mut cells = Vec::new();

            for ((change, column), (key, value)) in
                changes.iter().zip(&columns).zip(keys.iter().zip(prepared))
            {
                let mut cell = Map::new();
                cell.insert("id".to_owned(), change.id.clone());
                cell.insert("column".to_owned(), Value::String(column.key.clone()));
                cell.extend(
                    self.cell_result(
                        column,
                        key,
                        self.row_in(&fresh, key),
                        self.row_in(&rows, key),
                        value,
                    )
                    .map_err(into_laravel_error)?,
                );
                cells.push(Value::Object(cell));
            }

            Ok(cells)
        })
        .await
    }

    async fn typed_keys(
        &self,
        base: &Builder,
        changes: &[CellSubmission],
    ) -> laravel::Result<Vec<Option<Value>>> {
        let Some(key) = self.sample_row_key(base).await? else {
            return Ok(vec![None; changes.len()]);
        };

        Ok(changes
            .iter()
            .map(|change| typed_row_key(&key, &change.id))
            .collect())
    }

    async fn find_rows(&self, base: &Builder, keys: &[Value]) -> laravel::Result<Vec<T>> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }

        let mut rows = base
            .clone()
            .unordered()
            .filter(row_keys_condition(
                &self.scope.qualified(&self.row_key),
                keys,
            ))
            .get::<T>()
            .await?;

        self.load_relations(&mut rows).await?;

        Ok(rows)
    }

    fn row_in<'rows>(&self, rows: &'rows [T], key: &Value) -> Option<&'rows T> {
        rows.iter()
            .find(|row| self.row_key_of(row).is_ok_and(|row_key| row_key == *key))
    }

    async fn take_row(
        &self,
        base: &Builder,
        rows: &mut Vec<T>,
        key: &Value,
    ) -> laravel::Result<Option<T>> {
        let found = rows
            .iter()
            .position(|row| self.row_key_of(row).is_ok_and(|row_key| row_key == *key));

        if let Some(index) = found {
            return Ok(Some(rows.swap_remove(index)));
        }

        self.find_row(base, key).await
    }

    async fn typed_key(&self, base: &Builder, id: &Value) -> laravel::Result<Option<Value>> {
        Ok(self
            .sample_row_key(base)
            .await?
            .and_then(|key| typed_row_key(&key, id)))
    }

    async fn sample_row_key(&self, base: &Builder) -> laravel::Result<Option<Value>> {
        let sample = base.clone().unordered().limit(1).get::<T>().await?;

        let Some(row) = sample.first() else {
            return Ok(None);
        };

        self.row_key_of(row).map(Some).map_err(into_laravel_error)
    }

    async fn find_row(&self, base: &Builder, key: &Value) -> laravel::Result<Option<T>> {
        let mut rows = base
            .clone()
            .unordered()
            .filter(row_keys_condition(
                &self.scope.qualified(&self.row_key),
                std::slice::from_ref(key),
            ))
            .limit(1)
            .get::<T>()
            .await?;

        self.load_relations(&mut rows).await?;

        Ok(rows.pop())
    }

    fn prepare_value(
        &self,
        column: &Column<T>,
        row: Option<&T>,
        value: &Value,
    ) -> std::result::Result<Value, CellRefusal> {
        let Some(row) = row else {
            return Err(CellRefusal::NotFound);
        };

        let Some(editable) = &column.editable else {
            return Err(CellRefusal::NotFound);
        };

        if !editable.allows(row) {
            return Err(CellRefusal::Forbidden);
        }

        editable
            .validated(value, &column.label)
            .map_err(CellRefusal::Invalid)
    }

    async fn saved_copy(
        &self,
        base: &Builder,
        column: &Column<T>,
        key: &Value,
    ) -> laravel::Result<Option<T>> {
        if !saves_itself(column) {
            return Ok(None);
        }

        self.find_row(base, key).await
    }

    async fn store_cell(
        &self,
        base: &Builder,
        column: &Column<T>,
        key: &Value,
        row: T,
        value: Value,
    ) -> laravel::Result<Option<T>> {
        if let Some(editable) = column
            .editable
            .as_ref()
            .filter(|editable| editable.has_save_callback())
        {
            editable.save(row, value).await?;

            return Ok(None);
        }

        self.update_column(base, column, key, Some(&row), value)
            .await?;

        Ok(Some(row))
    }

    async fn update_column(
        &self,
        base: &Builder,
        column: &Column<T>,
        key: &Value,
        row: Option<&T>,
        value: Value,
    ) -> laravel::Result<()> {
        let current = serde_json::to_value(row).unwrap_or(Value::Null);
        let stored_value = stored_like(value, dotted::get(&current, &column.key));

        base.clone()
            .unordered()
            .filter(row_keys_condition(&self.row_key, std::slice::from_ref(key)))
            .update(cell_values(&column.key, stored_value))
            .await?;

        Ok(())
    }

    fn cell_result(
        &self,
        column: &Column<T>,
        key: &Value,
        fresh: Option<&T>,
        stored: Option<&T>,
        value: Value,
    ) -> Result<Map<String, Value>> {
        let (row, stale) = match (fresh, stored) {
            (Some(fresh), _) => (fresh, false),
            (None, Some(stored)) => (stored, true),
            (None, None) => {
                return Err(Error::Definition(format!(
                    "the row [{key}] could not be read back after its [{}] cell was saved",
                    column.key
                )));
            }
        };

        let mut item = serde_json::to_value(row)?;

        if stale {
            dotted::set(&mut item, &column.key, value);
        }

        let transformed = self.transform_item(item.clone(), row)?;

        let mut result = Map::new();
        result.insert(
            "value".to_owned(),
            dotted::get(&item, &column.key)
                .cloned()
                .unwrap_or(Value::Null),
        );
        result.insert(
            "display".to_owned(),
            dotted::get(&transformed, &column.key)
                .cloned()
                .unwrap_or(Value::Null),
        );
        result.insert(
            "editable".to_owned(),
            Value::Bool(
                transformed
                    .get("__editable")
                    .and_then(|cells| cells.get(&column.key))
                    .is_some(),
            ),
        );

        Ok(result)
    }

    pub(crate) async fn move_row(&self, submission: ReorderSubmission) -> laravel::Result<()> {
        let Some(reorder) = &self.reorder else {
            return Err(laravel::abort(404));
        };

        if !reorder.authorized {
            return Err(laravel::abort_with(403, "This action is unauthorized."));
        }

        let Source::Query(base) = &self.source else {
            return Err(into_laravel_error(Error::Definition(
                "rows can only be reordered on a table that is built from a query".to_owned(),
            )));
        };

        if submission.id == submission.to {
            return Ok(());
        }

        let positions = self.position_query(base, &reorder.column);

        db::transaction(async |transaction| {
            let mut rows = positions
                .get::<(StoredKey, Option<StoredPosition>)>()
                .await?;

            sort_by_position(&mut rows, transaction.driver() == db::Driver::Postgres);

            let index_of = |id: &str| rows.iter().position(|(key, _)| key.text() == id);

            let (Some(from), Some(to)) = (index_of(&submission.id), index_of(&submission.to))
            else {
                let mut errors = InvalidInput::new();
                errors.add(
                    "id",
                    "Both rows must belong to the table that is reordered.",
                );
                return Err(errors.into());
            };

            let moved = rows.remove(from);
            rows.insert(to, moved);

            for (position, (key, stored)) in (1_i64..).zip(&rows) {
                if stored.as_ref().is_some_and(|stored| stored.is(position)) {
                    continue;
                }

                base.clone()
                    .unordered()
                    .filter(row_key_equals(&self.row_key, key))
                    .update(Values::new().set(&reorder.column, position))
                    .await?;
            }

            Ok(())
        })
        .await
    }

    fn position_query(&self, base: &Builder, column: &str) -> Builder {
        let mut query = base.clone().select([self.row_key.as_str(), column]);

        let default_sort = self.default_sort.strip_prefix('-');
        let default_column = default_sort.unwrap_or(&self.default_sort);

        if !default_column.is_empty() && default_column != column {
            query = match default_sort {
                Some(_) => query.order_by(col(default_column).desc()),
                None => query.order_by(col(default_column).asc()),
            };
        }

        query.order_by(col(&self.row_key).asc()).lock_for_update()
    }

    pub(crate) fn export_response(&self, request: &TableRequest) -> laravel::Result<Response> {
        let Some(export) = &self.export else {
            return Err(laravel::abort(404));
        };

        if !export.authorized {
            return Err(laravel::abort_with(403, "This action is unauthorized."));
        }

        self.validate_relations().map_err(into_laravel_error)?;

        self.filters
            .iter()
            .try_for_each(Filter::validate_options)
            .map_err(into_laravel_error)?;

        let display_timezones = self
            .filters
            .iter()
            .map(Filter::validated_timezone)
            .collect::<Result<Vec<_>>>()
            .map_err(into_laravel_error)?;

        let (filter_values, search_values) = self.requested_values(request);
        let parsed_search = self.parsed_search(&search_values, &display_timezones);

        let writer = CsvWriter::new(export.delimiter, export.decimal_separator.as_deref());
        let columns = self.export_columns(export);

        let heading = format!(
            "{BYTE_ORDER_MARK}{}",
            writer.heading(
                &columns
                    .iter()
                    .map(|column| column.label.clone())
                    .collect::<Vec<_>>()
            )
        );

        let base = match &self.source {
            Source::Query(base) => base,
            Source::Rows(source) => {
                let lines: Vec<laravel::Result<String>> = self
                    .searched_rows(source, &search_values, parsed_search.as_ref())
                    .map_err(into_laravel_error)?
                    .iter()
                    .map(|row| export_line(&writer, &columns, row).map_err(into_laravel_error))
                    .collect();

                let body = stream::once(async move { Ok::<String, laravel::Error>(heading) })
                    .chain(stream::iter(lines));

                return Ok(Download::try_stream(self.export_filename(export), body)
                    .content_type(CSV_CONTENT_TYPE)
                    .into_response());
            }
        };

        let sort = self.applied_sort(request.text(&self.query_key("sort")));
        let query = self.filtered_query(
            base,
            sort,
            &filter_values,
            &display_timezones,
            &search_values,
            parsed_search.as_ref(),
        );

        let query = match self.scope.qualified_model_key() {
            Some(key) => query.order_by(col(key).asc()),
            None => query,
        };

        let rows = if self.relations.is_empty() {
            query
                .cursor::<T>()
                .map(move |row| {
                    row.and_then(|row| {
                        export_line(&writer, &columns, &row).map_err(into_laravel_error)
                    })
                })
                .boxed()
        } else {
            let relations = self.relations.clone();

            query
                .chunk::<T>(EXPORT_CHUNK_SIZE)
                .then(move |chunk| {
                    let relations = relations.clone();

                    async move {
                        let mut rows = chunk?;

                        for relation in &relations {
                            relation.load(&mut rows).await?;
                        }

                        Ok(rows)
                    }
                })
                .map(move |chunk| {
                    chunk.and_then(|rows| {
                        rows.iter()
                            .map(|row| export_line(&writer, &columns, row))
                            .collect::<Result<String>>()
                            .map_err(into_laravel_error)
                    })
                })
                .boxed()
        };

        let body = stream::once(async move { Ok::<String, laravel::Error>(heading) }).chain(rows);

        Ok(Download::try_stream(self.export_filename(export), body)
            .content_type(CSV_CONTENT_TYPE)
            .into_response())
    }

    fn export_columns(&self, export: &Export) -> Vec<Column<T>> {
        let Some(selection) = &export.columns else {
            return self
                .columns
                .iter()
                .filter(|column| column.export)
                .cloned()
                .collect();
        };

        selection
            .iter()
            .map(|(key, label)| {
                let column = self
                    .columns
                    .iter()
                    .find(|column| column.key == *key)
                    .cloned()
                    .unwrap_or_else(|| Column::new(key.clone()));

                match label {
                    Some(label) => column.label(label.clone()),
                    None => column,
                }
            })
            .collect()
    }

    fn export_filename(&self, export: &Export) -> String {
        let filename = export
            .filename
            .clone()
            .filter(|filename| !filename.is_empty())
            .unwrap_or_else(|| {
                let name = if self.name == DEFAULT_NAME {
                    DEFAULT_EXPORT_NAME
                } else {
                    &self.name
                };

                format!("{}-{}", name.slug(), laravel::now().strftime("%Y-%m-%d"))
            });

        filename.finish(".csv")
    }

    pub(crate) async fn perform_bulk_action(
        &self,
        submission: BulkSubmission,
    ) -> laravel::Result<()> {
        let key = decode_text(&submission.action).map_or(0, |key| php_integer(&key));

        let action = usize::try_from(key)
            .ok()
            .and_then(|key| self.bulk_actions.get(key))
            .ok_or_else(|| laravel::abort(404))?;

        if !action.authorized {
            return Err(laravel::abort_with(403, "This action is unauthorized."));
        }

        let choice = validated_choice(action, submission.choice.as_ref())?;

        let Source::Query(base) = &self.source else {
            return Ok(());
        };

        self.validate_relations().map_err(into_laravel_error)?;

        let row_keys = if submission.selects_all_rows() || action.each.is_none() {
            None
        } else {
            Some(self.typed_row_keys(base, &submission.ids).await?)
        };
        let selection = BulkSelection {
            ids: submission.ids.clone(),
            choice: choice.clone(),
        };

        if let Some(before) = &action.before {
            before(selection.clone()).await?;
        }

        if let Some(each) = &action.each
            && !matches!(row_keys, Some(None))
        {
            let query = self
                .bulk_query(base, &submission, row_keys.flatten().as_deref())
                .map_err(into_laravel_error)?;

            self.each_row(query, |row| each(row, choice.clone()))
                .await?;
        }

        if let Some(after) = &action.after {
            after(selection).await?;
        }

        Ok(())
    }

    async fn typed_row_keys(
        &self,
        base: &Builder,
        ids: &[Value],
    ) -> laravel::Result<Option<Vec<Value>>> {
        let Some(key) = self.sample_row_key(base).await? else {
            return Ok(None);
        };

        let typed: Option<Vec<Value>> = ids.iter().map(|id| typed_row_key(&key, id)).collect();

        typed.map(Some).ok_or_else(|| {
            let mut errors = laravel::validation::InvalidInput::new();
            errors.add("ids", "The ids field must hold keys of the rows.");
            errors.into()
        })
    }

    fn bulk_query(
        &self,
        base: &Builder,
        submission: &BulkSubmission,
        row_keys: Option<&[Value]>,
    ) -> Result<Builder> {
        if let Some(row_keys) = row_keys {
            return Ok(base.clone().filter(row_keys_condition(
                &self.scope.qualified(&self.row_key),
                row_keys,
            )));
        }

        let request = match &submission.state {
            Some(state) => submission
                .query
                .with_posted_state(state, &[self.query_key("sort"), self.query_key("filter")]),
            None => submission.query.clone(),
        };

        self.filters.iter().try_for_each(Filter::validate_options)?;

        let display_timezones = self
            .filters
            .iter()
            .map(Filter::validated_timezone)
            .collect::<Result<Vec<_>>>()?;

        let (filter_values, search_values) = self.requested_values(&request);
        let parsed_search = self.parsed_search(&search_values, &display_timezones);

        Ok(self.filtered_query(
            base,
            "",
            &filter_values,
            &display_timezones,
            &search_values,
            parsed_search.as_ref(),
        ))
    }

    async fn each_row<F>(&self, query: Builder, each: F) -> laravel::Result<()>
    where
        F: Fn(
            T,
        )
            -> std::pin::Pin<Box<dyn std::future::Future<Output = laravel::Result<()>> + Send>>,
    {
        let row_key = self.scope.qualified(&self.row_key);
        let query = query.unordered().order_by(col(&row_key).asc());
        let mut after: Option<Value> = None;

        loop {
            let mut page = query.clone().limit(BULK_ACTION_CHUNK_SIZE);

            if let Some(last) = &after {
                page = page.filter(greater_than(&row_key, last));
            }

            let mut rows = page.get::<T>().await?;
            self.load_relations(&mut rows).await?;

            let complete = rows.len() as u64 == BULK_ACTION_CHUNK_SIZE;

            let last = match rows.last() {
                Some(row) => Some(self.row_key_of(row).map_err(into_laravel_error)?),
                None => None,
            };

            if complete && last == after {
                return Err(into_laravel_error(Error::Definition(format!(
                    "the row key [{}] did not increase between pages, so bulk actions cannot page through the rows",
                    self.row_key
                ))));
            }

            for row in rows {
                each(row).await?;
            }

            if !complete {
                return Ok(());
            }

            after = last;
        }
    }

    fn row_key_of(&self, row: &T) -> Result<Value> {
        let serialized = serde_json::to_value(row)?;

        match serialized.get(&self.row_key) {
            Some(key @ (Value::Number(_) | Value::String(_))) => Ok(key.clone()),
            _ => Err(Error::Definition(format!(
                "bulk actions need the row key [{}] as a number or text in every row",
                self.row_key
            ))),
        }
    }

    fn applied_sort<'sort>(&'sort self, requested_sort: Option<&'sort str>) -> &'sort str {
        let Some(sort) = requested_sort else {
            return &self.default_sort;
        };

        let key = sort.strip_prefix('-').unwrap_or(sort);

        if self
            .columns
            .iter()
            .any(|column| column.sortable && column.key == key)
        {
            return sort;
        }

        &self.default_sort
    }

    fn filtered_query(
        &self,
        base: &Builder,
        sort: &str,
        filter_values: &[Option<String>],
        display_timezones: &[Option<TimeZone>],
        search_values: &[Option<String>],
        parsed_search: Option<&ParsedSearch>,
    ) -> Builder {
        let mut query = base.clone();

        for ((filter, value), display_timezone) in self
            .filters
            .iter()
            .zip(filter_values)
            .zip(display_timezones)
        {
            if let Some(value) = value {
                query = filter.apply(query, value, display_timezone.as_ref(), &self.scope);
            }
        }

        for token in parsed_search.map_or(&[][..], |search| &search.tokens) {
            let scope = TokenScope {
                columns: &self.scope,
                display_timezone: display_timezones.get(token.filter).and_then(Option::as_ref),
                base,
                row_key: self.scope.qualified(&self.row_key),
            };

            query = self.filters[token.filter].apply_token(query, token, &scope);
        }

        for (search, value) in self.search_inputs.iter().zip(search_values) {
            if let Some(term) = Self::search_term(search, value.as_deref(), parsed_search) {
                query = search.apply(query, &term, &self.scope);
            }
        }

        let (key, descending) = match sort.strip_prefix('-') {
            Some(key) => (key, true),
            None => (sort, false),
        };

        if key.is_empty() {
            return query;
        }

        let query = query.order_by(self.scope.order(key, descending));

        match self.scope.qualified_model_key() {
            Some(model_key) if self.scope.is_related(key) => query.order_by(col(model_key).asc()),
            _ => query,
        }
    }

    fn resolve_per_page(
        &self,
        configured_options: &[u64],
        configured: u64,
        request: &TableRequest,
    ) -> (Vec<u64>, u64) {
        let mut options = configured_options.to_vec();

        if matches!(self.pagination, Paging::PerPage(size) if size != 0)
            && !options.contains(&configured)
        {
            options.push(configured);
        }

        let requested = request
            .text(&self.query_key("perPage"))
            .map_or(configured, leading_integer);

        let per_page = if options.contains(&requested) {
            requested
        } else {
            configured
        };

        if !options.contains(&per_page) {
            options.push(per_page);
        }

        options.sort_unstable();

        (options, per_page)
    }

    async fn paginate_query(
        &self,
        query: &Builder,
        per_page: u64,
        request: &TableRequest,
    ) -> Result<Pagination<T>> {
        let page_key = self.query_key("page");

        let page = request
            .text(&page_key)
            .and_then(|page| page.parse::<u64>().ok())
            .filter(|page| *page >= 1)
            .unwrap_or(1);

        let paginator = query
            .paginate::<T>(per_page)
            .page_name(&page_key)
            .page(page)
            .await?
            .with_path(request.url())
            .appends(request.query_pairs_without(&page_key));

        let mut items = Vec::new();

        let summary = serde_json::to_value(paginator.map(|item| {
            items.push(item);
            Value::Null
        }))?;

        let props = json!({
            "current_page": summary["current_page"],
            "from": summary["from"],
            "to": summary["to"],
            "total": summary["total"],
            "per_page": summary["per_page"],
            "last_page": summary["last_page"],
            "links": summary["links"],
            "first_page_url": summary["first_page_url"],
            "last_page_url": summary["last_page_url"],
            "next_page_url": summary["next_page_url"],
            "prev_page_url": summary["prev_page_url"],
        });

        Ok(Pagination { items, props })
    }

    fn resolve_row_actions(&self, rows: &[T], data: &[Value]) -> Vec<Vec<Value>> {
        if self.row_actions.is_empty() {
            return Vec::new();
        }

        let default_icons: Vec<Option<&str>> = self
            .row_actions
            .iter()
            .map(|action| self.default_icon_for(action))
            .collect();

        rows.iter()
            .zip(data)
            .map(|(row, item)| {
                let row_key = item
                    .get("__key")
                    .filter(|key| key.is_string() || key.is_i64() || key.is_u64());

                self.row_actions
                    .iter()
                    .zip(&default_icons)
                    .filter_map(|(action, default_icon)| {
                        let mut resolved =
                            action.resolve(row, self.row_actions_icon_only, *default_icon)?;

                        if let Some(row_key) = row_key {
                            resolved.insert("rowKey".to_owned(), row_key.clone());
                        }

                        Some(Value::Object(resolved))
                    })
                    .collect()
            })
            .collect()
    }

    fn resolve_column_links(&self, rows: &[T]) -> Vec<Value> {
        let linked: Vec<&Column<T>> = self
            .columns
            .iter()
            .filter(|column| column.has_url())
            .collect();

        if linked.is_empty() {
            return Vec::new();
        }

        rows.iter()
            .map(|row| {
                php_object(
                    linked
                        .iter()
                        .filter_map(|column| {
                            column
                                .url_for(row)
                                .map(|url| (column.key.clone(), Value::String(url)))
                        })
                        .collect(),
                )
            })
            .collect()
    }

    fn default_icon_for(&self, action: &RowAction<T>) -> Option<&str> {
        let icon_for = |key: &str| {
            self.default_row_action_icons
                .iter()
                .find(|(icon_key, _)| icon_key == key)
                .map(|(_, icon)| icon.as_str())
        };

        icon_for(&action.key).or_else(|| {
            if action.method == Method::Delete {
                icon_for("delete")
            } else {
                None
            }
        })
    }

    fn transform_row(&self, row: &T) -> Result<Value> {
        self.transform_item(serde_json::to_value(row)?, row)
    }

    fn transform_item(&self, mut item: Value, row: &T) -> Result<Value> {
        if !item.is_object() {
            return Err(serde_json::Error::io(std::io::Error::other(
                "a table row must serialize to an object",
            ))
            .into());
        }

        let row_key = dotted::get(&item, &self.row_key).cloned();
        let editable_cells = match row_key {
            Some(_) => self.editable_cells(&item, row)?,
            None => None,
        };

        for column in &self.columns {
            let raw = dotted::get(&item, &column.key).cloned();

            let value = match &column.format {
                None => match raw {
                    Some(Value::String(text)) => Value::String(escape(&text)),
                    _ => continue,
                },
                Some(Format::Escaped(format)) => {
                    match format(raw.as_ref().unwrap_or(&Value::Null), row) {
                        Value::String(text) => Value::String(escape(&text)),
                        other => other,
                    }
                }
                Some(Format::Html(format)) => {
                    Value::String(format(raw.as_ref().unwrap_or(&Value::Null), row))
                }
            };

            dotted::set(&mut item, &column.key, value);
        }

        if let (Some(key), Value::Object(object)) = (row_key, &mut item) {
            object.insert("__key".to_owned(), key);

            if let Some(cells) = editable_cells {
                object.insert("__editable".to_owned(), cells);
            }
        }

        self.apply_row_class(&mut item, row)?;
        self.apply_selection_presets(&mut item, row)?;

        Ok(item)
    }

    fn apply_row_class(&self, item: &mut Value, row: &T) -> Result<()> {
        let (Some(row_class), Value::Object(object)) = (&self.row_class, item) else {
            return Ok(());
        };

        if object.contains_key("__class") {
            return Err(Error::Definition(
                "a row already has a [__class] value, which row_class would overwrite: rename that column or alias it in the query".to_owned(),
            ));
        }

        if let Some(classes) = row_class(row).into_value() {
            object.insert("__class".to_owned(), classes);
        }

        Ok(())
    }

    fn apply_selection_presets(&self, item: &mut Value, row: &T) -> Result<()> {
        let Value::Object(object) = item else {
            return Ok(());
        };

        if self.selection_presets.is_empty() {
            return Ok(());
        }

        if object.contains_key("__selectionPresets") {
            return Err(Error::Definition(
                "a row already has a [__selectionPresets] value, which selection_preset would overwrite: rename that column or alias it in the query".to_owned(),
            ));
        }

        let matching: Vec<Value> = self
            .selection_presets
            .iter()
            .enumerate()
            .filter(|(_, (_, _, matches))| matches(row))
            .map(|(key, _)| Value::String(key.to_string()))
            .collect();

        if !matching.is_empty() {
            object.insert("__selectionPresets".to_owned(), Value::Array(matching));
        }

        Ok(())
    }
}

enum CellRefusal {
    NotFound,
    Forbidden,
    Invalid(Vec<String>),
}

impl CellRefusal {
    fn into_error(self, field: &str) -> laravel::Error {
        match self {
            Self::NotFound => laravel::abort(404),
            Self::Forbidden => laravel::abort_with(403, "This action is unauthorized."),
            Self::Invalid(messages) => {
                let mut errors = InvalidInput::new();

                for message in messages {
                    errors.add(field, message);
                }

                errors.into()
            }
        }
    }

    fn add_to(self, errors: &mut InvalidInput, field: &str) {
        match self {
            Self::NotFound => {
                errors.add(field, translation("inline_edit", "not_found"));
            }
            Self::Forbidden => {
                errors.add(field, translation("inline_edit", "forbidden"));
            }
            Self::Invalid(messages) => {
                for message in messages {
                    errors.add(field, message);
                }
            }
        }
    }
}

fn saves_itself<T>(column: &Column<T>) -> bool {
    column
        .editable
        .as_ref()
        .is_some_and(Editable::has_save_callback)
}

fn stored_like(value: Value, current: Option<&Value>) -> Value {
    match (value, current) {
        (Value::Bool(flag), Some(Value::Number(_))) => Value::from(i64::from(flag)),
        (value, _) => value,
    }
}

fn cell_values(column: &str, value: Value) -> Values {
    match value {
        Value::Null => Values::new().set(column, Option::<String>::None),
        Value::Bool(flag) => Values::new().set(column, flag),
        Value::Number(number) => match number.as_i64() {
            Some(integer) => Values::new().set(column, integer),
            None => Values::new().set(column, number.as_f64().unwrap_or_default()),
        },
        Value::String(text) => Values::new().set(column, text),
        other => Values::new().set(column, other.to_string()),
    }
}

fn export_line<T: Serialize>(writer: &CsvWriter, columns: &[Column<T>], row: &T) -> Result<String> {
    let item = serde_json::to_value(row)?;

    let cells: Vec<Value> = columns
        .iter()
        .map(|column| column.export_value(&dotted::export_value(&item, &column.key), row))
        .collect();

    Ok(writer.line(&cells))
}

async fn registered_signature_ttl(signed: &SignedTable, feature: &str) -> Result<Option<Duration>> {
    Ok(registered_table(signed, feature).await?.signature_ttl())
}

async fn registered_table(
    signed: &SignedTable,
    feature: &str,
) -> Result<laravel::container::Inject<TableRegistry>> {
    let registry = laravel::resolve::<TableRegistry>().await.map_err(|error| {
        Error::Definition(format!(
            "{feature} need the TableBuilderServiceProvider: {error}"
        ))
    })?;

    if !registry.contains(&signed.name) {
        return Err(Error::Definition(format!(
            "the table [{}] is not registered with the TableBuilderServiceProvider",
            signed.name
        )));
    }

    Ok(registry)
}

fn signed_table_url<H, A>(
    handler: H,
    signed: &SignedTable,
    ttl: Option<Duration>,
    feature: &str,
) -> Result<String>
where
    H: RouteHandler<A>,
{
    let mut pairs = Vec::new();

    if !signed.parameters.is_empty() {
        pairs.push(("params".to_owned(), encode_parameters(&signed.parameters)));
    }

    pairs.push(("table".to_owned(), encode_text(&signed.name)));

    let url = match ttl {
        Some(ttl) => laravel::url::temporary_signed_route(handler, ttl, pairs),
        None => laravel::url::signed_route(handler, pairs),
    };

    url.map_err(|error| {
        Error::Definition(format!("the {feature} url could not be signed: {error}"))
    })
}

fn bulk_action_url(
    request: &TableRequest,
    key: usize,
    slug: &str,
    signed: &SignedTable,
    ttl: Option<Duration>,
) -> Result<String> {
    let mut extra = vec![
        ("action".to_owned(), encode_text(&key.to_string())),
        ("slug".to_owned(), slug.to_owned()),
        ("table".to_owned(), encode_text(&signed.name)),
    ];

    if !signed.parameters.is_empty() {
        extra.push(("params".to_owned(), encode_parameters(&signed.parameters)));
    }

    let pairs = request.signed_query_pairs(&UNSIGNED_QUERY_KEYS, extra);

    let url = match ttl {
        Some(ttl) => laravel::url::temporary_signed_route(endpoint::bulk_action, ttl, pairs),
        None => laravel::url::signed_route(endpoint::bulk_action, pairs),
    };

    url.map_err(|error| {
        Error::Definition(format!("the bulk action url could not be signed: {error}"))
    })
}

fn validated_choice<T>(
    action: &BulkAction<T>,
    choice: Option<&Value>,
) -> laravel::Result<Option<String>> {
    if action.choices.is_empty() {
        return Ok(None);
    }

    let choice = match choice {
        None | Some(Value::Null) => None,
        Some(Value::String(choice)) if choice.is_empty() => None,
        Some(Value::String(choice)) => Some(Some(choice.clone())),
        Some(Value::Number(choice)) => Some(Some(choice.to_string())),
        Some(_) => Some(None),
    };

    let mut errors = laravel::validation::InvalidInput::new();

    match choice {
        None => {
            errors.add("choice", "The choice field is required.");
        }
        Some(Some(choice)) if action.choices.iter().any(|(value, _)| *value == choice) => {
            return Ok(Some(choice));
        }
        Some(_) => {
            errors.add("choice", "The selected choice is invalid.");
        }
    }

    Err(errors.into())
}

fn row_keys_condition(row_key: &str, ids: &[Value]) -> Condition {
    let mut integers = Vec::new();
    let mut floats = Vec::new();
    let mut texts = Vec::new();

    for id in ids {
        match id {
            Value::Number(number) => match (number.as_i64(), number.as_f64()) {
                (Some(integer), _) => integers.push(integer),
                (None, Some(float)) => floats.push(float),
                (None, None) => texts.push(number.to_string()),
            },
            Value::String(text) => texts.push(text.clone()),
            _ => {}
        }
    }

    let mut conditions = Vec::new();

    if !integers.is_empty() {
        conditions.push(col(row_key).is_in(integers));
    }

    if !floats.is_empty() {
        conditions.push(col(row_key).is_in(floats));
    }

    if !texts.is_empty() {
        conditions.push(col(row_key).is_in(texts));
    }

    if conditions.is_empty() {
        return col(row_key).is_in(Vec::<i64>::new());
    }

    db::any(conditions)
}

fn typed_row_key(key: &Value, id: &Value) -> Option<Value> {
    match (key, id) {
        (Value::String(_), Value::String(_)) => Some(id.clone()),
        (Value::String(_), Value::Number(number)) => Some(Value::String(number.to_string())),
        (Value::Number(key), Value::Number(number)) if key.is_f64() => {
            number.as_f64().map(Value::from)
        }
        (Value::Number(key), Value::String(text)) if key.is_f64() => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|float| float.is_finite())
            .map(Value::from),
        (Value::Number(_), Value::Number(number)) => number.as_i64().map(Value::from),
        (Value::Number(_), Value::String(text)) => text
            .parse::<i64>()
            .ok()
            .filter(|integer| integer.to_string() == *text)
            .map(Value::from),
        _ => None,
    }
}

fn row_key_equals(row_key: &str, key: &StoredKey) -> Condition {
    match &key.0 {
        Value::Number(number) => match number.as_i64() {
            Some(integer) => col(row_key).eq(integer),
            None => col(row_key).eq(number.to_string()),
        },
        Value::String(text) => col(row_key).eq(text.clone()),
        other => col(row_key).eq(other.to_string()),
    }
}

fn greater_than(row_key: &str, last: &Value) -> Condition {
    match last {
        Value::Number(number) => match (number.as_i64(), number.as_f64()) {
            (Some(integer), _) => col(row_key).gt(integer),
            (None, Some(float)) => col(row_key).gt(float),
            (None, None) => col(row_key).gt(number.to_string()),
        },
        Value::String(text) => col(row_key).gt(text.clone()),
        other => col(row_key).gt(other.to_string()),
    }
}

fn into_laravel_error(error: Error) -> laravel::Error {
    match error {
        Error::Database(error) => error,
        other => laravel::Error::from(other),
    }
}

fn php_integer(text: &str) -> i64 {
    let text = text.trim_start();
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };

    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    let value = digits.parse::<i64>().unwrap_or(0);

    if negative { -value } else { value }
}

fn leading_integer(text: &str) -> u64 {
    let digits: String = text
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();

    digits.parse().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use laravel::db;
    use serde::Serialize;

    use super::{Table, leading_integer, php_integer};
    use crate::endpoint::BulkSubmission;
    use crate::{Error, Export, Filter, TableRequest};

    #[derive(db::FromRow, Serialize)]
    struct Row {
        id: i64,
    }

    const COMMA_OPTION_ERROR: &str = "the option [open,closed] of the multiple [status] filter contains a comma, which separates its values";

    fn table_with_a_comma_option() -> Table<Row> {
        Table::for_query(db::table("tickets"))
            .filter(Filter::select("status", [("open,closed", "Open or closed")]).multiple(true))
            .exportable(Export::new())
    }

    #[test]
    fn the_export_refuses_a_multiple_filter_with_a_comma_option() {
        let request = TableRequest::new("http://localhost/table/export", "");
        let Err(error) = table_with_a_comma_option().export_response(&request) else {
            panic!("the export was not refused");
        };

        assert!(error.to_string().contains(COMMA_OPTION_ERROR), "{error}");
    }

    #[test]
    fn the_bulk_query_refuses_a_multiple_filter_with_a_comma_option() {
        let submission = BulkSubmission {
            action: "0".to_owned(),
            ids: Vec::new(),
            all_rows: true,
            state: None,
            choice: None,
            query: TableRequest::new("http://localhost/table/bulk-action", ""),
        };

        let error = table_with_a_comma_option()
            .bulk_query(&db::table("tickets"), &submission, None)
            .unwrap_err();

        assert!(matches!(&error, Error::Definition(message) if message == COMMA_OPTION_ERROR));
    }

    #[test]
    fn it_casts_the_action_key_like_php_int_cast() {
        assert_eq!(php_integer("1"), 1);
        assert_eq!(php_integer(" 12abc"), 12);
        assert_eq!(php_integer("-1"), -1);
        assert_eq!(php_integer("abc"), 0);
    }

    #[test]
    fn it_casts_per_page_like_php_int_cast() {
        assert_eq!(leading_integer("10"), 10);
        assert_eq!(leading_integer("7abc"), 7);
        assert_eq!(leading_integer("abc"), 0);
    }
}
