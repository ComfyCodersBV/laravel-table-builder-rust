use laravel::db::{Builder, FromRow, col};
use laravel::time::tz::TimeZone;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::column::{Column, Format};
use crate::filter::{Filter, php_object};
use crate::html::escape;
use crate::row_action::{Method, RowAction};
use crate::search::SearchInput;
use crate::total::{self, Total};
use crate::{Result, TableRequest};

pub const SCHEMA_VERSION: &str = "1.9";

const DEFAULT_NAME: &str = "default";
const GLOBAL_SEARCH_KEY: &str = "global";
const DEFAULT_PER_PAGE: u64 = 25;
const DEFAULT_PER_PAGE_OPTIONS: [u64; 4] = [10, 25, 50, 100];

#[must_use]
pub struct Table<T> {
    query: Builder,
    name: String,
    query_prefix: Option<String>,
    filter_query_key: Option<String>,
    columns: Vec<Column<T>>,
    filters: Vec<Filter>,
    search_inputs: Vec<SearchInput>,
    default_sort: String,
    per_page_options: Vec<u64>,
    pagination: Paging,
    row_key: String,
    totals: Vec<Total<T>>,
    totals_label: Option<String>,
    row_actions: Vec<RowAction<T>>,
    row_actions_icon_only: bool,
    default_row_action_icons: Vec<(String, String)>,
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

impl<T> Table<T>
where
    T: FromRow + Serialize + Send + 'static,
{
    pub fn for_query(query: Builder) -> Self {
        Self {
            query,
            name: DEFAULT_NAME.to_owned(),
            query_prefix: None,
            filter_query_key: None,
            columns: Vec::new(),
            filters: Vec::new(),
            search_inputs: Vec::new(),
            default_sort: String::new(),
            per_page_options: DEFAULT_PER_PAGE_OPTIONS.to_vec(),
            pagination: Paging::Disabled,
            row_key: "id".to_owned(),
            totals: Vec::new(),
            totals_label: None,
            row_actions: Vec::new(),
            row_actions_icon_only: false,
            default_row_action_icons: Vec::new(),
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
            let search = SearchInput::new(&column.key, [&column.key]).label(&column.label);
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
        self.search_input(SearchInput::new(GLOBAL_SEARCH_KEY, columns).label("Search..."))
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
        self.per_page_options = options.into_iter().collect();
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
        let display_timezones = self
            .filters
            .iter()
            .map(Filter::validated_timezone)
            .collect::<Result<Vec<_>>>()?;

        self.totals.iter().try_for_each(Total::validate)?;
        self.row_actions.iter().try_for_each(RowAction::validate)?;

        let requested_filters = request.object(&self.query_key("filter"));
        let requested_sort = request.text(&self.query_key("sort"));

        let filter_values: Vec<Option<String>> = self
            .filters
            .iter()
            .map(|filter| filter.value(requested_filters))
            .collect();

        let search_values: Vec<Option<String>> = self
            .search_inputs
            .iter()
            .map(|search| search.value(requested_filters))
            .collect();

        let sort = self.applied_sort(requested_sort);
        let query = self.filtered_query(sort, &filter_values, &display_timezones, &search_values);

        let configured = match self.pagination {
            Paging::Disabled => None,
            Paging::PerPage(per_page) => Some(per_page),
            Paging::ConfiguredDefault => Some(DEFAULT_PER_PAGE),
        };

        let (rows, pagination, per_page_options) = match configured {
            None => (
                query.get::<T>().await?,
                Value::Null,
                self.per_page_options.clone(),
            ),
            Some(per_page) => {
                let (options, per_page) = self.resolve_per_page(per_page, request);
                let page = self.paginate_query(&query, per_page, request).await?;

                (page.items, page.props, options)
            }
        };

        let totals =
            total::resolve(&self.totals, self.totals_label.as_deref(), &query, &rows).await?;

        let data = rows
            .iter()
            .map(|row| self.transform_row(row))
            .collect::<Result<Vec<Value>>>()?;

        let row_actions = self.resolve_row_actions(&rows, &data);

        let visible_columns = request.texts(&self.query_key("columns"));

        Ok(json!({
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
            "searchPlacement": "inline",
            "perPageOptions": per_page_options,
            "defaultSort": self.default_sort,
            "bulkActions": [],
            "bulkActionsAlwaysVisible": false,
            "rowLinks": [],
            "rowLinkType": "",
            "rowLinkTarget": "_self",
            "rowLinkMethod": "get",
            "columnLinks": [],
            "cellClass": "",
            "headClass": "",
            "density": "normal",
            "rowActions": row_actions,
            "emptyState": {
                "title": null,
                "description": null,
                "filteredTitle": null,
                "filteredDescription": null,
            },
            "rowKey": self.row_key,
            "reorder": null,
            "queryKeys": {
                "sort": self.query_key("sort"),
                "filter": self.query_key("filter"),
                "page": self.query_key("page"),
                "perPage": self.query_key("perPage"),
                "columns": self.query_key("columns"),
                "layout": self.query_key("layout"),
            },
            "totals": totals,
            "export": null,
            "columnToggle": self.columns.iter().any(|column| column.can_be_hidden.unwrap_or(true)),
            "layout": "table",
            "defaultLayout": "table",
            "layoutToggle": false,
            "gridBelow": null,
        }))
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
        sort: &str,
        filter_values: &[Option<String>],
        display_timezones: &[Option<TimeZone>],
        search_values: &[Option<String>],
    ) -> Builder {
        let mut query = self.query.clone();

        for ((filter, value), display_timezone) in self
            .filters
            .iter()
            .zip(filter_values)
            .zip(display_timezones)
        {
            if let Some(value) = value {
                query = filter.apply(query, value, display_timezone.as_ref());
            }
        }

        for (search, value) in self.search_inputs.iter().zip(search_values) {
            if let Some(value) = value {
                query = search.apply(query, value);
            }
        }

        match sort.strip_prefix('-') {
            Some("") => query,
            Some(key) => query.order_by(col(key).desc()),
            None if sort.is_empty() => query,
            None => query.order_by(col(sort).asc()),
        }
    }

    fn resolve_per_page(&self, configured: u64, request: &TableRequest) -> (Vec<u64>, u64) {
        let mut options = self.per_page_options.clone();

        if matches!(self.pagination, Paging::PerPage(_)) && !options.contains(&configured) {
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
        let Value::Object(mut item) = serde_json::to_value(row)? else {
            return Err(serde_json::Error::io(std::io::Error::other(
                "a table row must serialize to an object",
            ))
            .into());
        };

        let row_key = item.get(&self.row_key).cloned();

        for column in &self.columns {
            let raw = item.get(&column.key).cloned().unwrap_or(Value::Null);

            let value = match &column.format {
                None => match raw {
                    Value::String(text) => Value::String(escape(&text)),
                    other => other,
                },
                Some(Format::Escaped(format)) => match format(&raw, row) {
                    Value::String(text) => Value::String(escape(&text)),
                    other => other,
                },
                Some(Format::Html(format)) => Value::String(format(&raw, row)),
            };

            if column.format.is_some() || item.contains_key(&column.key) {
                item.insert(column.key.clone(), value);
            }
        }

        if let Some(key) = row_key {
            item.insert("__key".to_owned(), key);
        }

        Ok(Value::Object(item))
    }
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
    use super::leading_integer;

    #[test]
    fn it_casts_per_page_like_php_int_cast() {
        assert_eq!(leading_integer("10"), 10);
        assert_eq!(leading_integer("7abc"), 7);
        assert_eq!(leading_integer("abc"), 0);
    }
}
