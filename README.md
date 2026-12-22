# tranquil-tools-table-builder

A [Laravel Rust](https://laravel.com/rust/docs) port of the core of [`tranquil-tools/laravel-table-builder`](https://github.com/ComfyCodersBV/laravel-table-builder). Define a table in Rust: columns, filters, search, sorting and pagination. The crate turns it into the same Inertia props as the PHP package, so the unchanged Vue renderer [`laravel-vue-table-builder`](https://github.com/ComfyCodersBV/laravel-vue-table-builder) displays it.

The documentation is on [docs.comfycoders.nl](https://docs.comfycoders.nl/laravel-crud-builder-rust/v1/table-builder/index).

## Installation

```shell
cargo add tranquil-tools-table-builder
```

Your application enables the database driver of `laravel-rust`, so no feature is needed there. Only to build the crate on its own, add one: `cargo add tranquil-tools-table-builder --features sqlite`, or `mysql` or `postgres`.

The crate supports `laravel-rust` 0.1.4 and later 0.1 releases. It runs on SQLite, MySQL, MariaDB and PostgreSQL.

`laravel-rust` only compiles with a database driver enabled. Your application already enables one, and Cargo shares it with this crate. To build the crate on its own, enable the matching feature: `sqlite`, `mysql` or `postgres`.

## Usage

```rust
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::Value;
use tranquil_tools_table_builder::{Alignment, Column, Filter, Table, TableRequest};

#[derive(db::FromRow, Serialize)]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub sku: String,
    pub category: String,
    pub price: f64,
}

pub async fn index(request: Request) -> laravel::Result<Page> {
    let table = Table::for_query(db::table("products"))
        .name("products")
        .with_global_search(["name", "sku"])
        .filter(Filter::select("category", [("office", "Office"), ("kitchen", "Kitchen")]))
        .filter(Filter::text("sku").label("SKU"))
        .column(Column::new("name").label("Name").sortable())
        .column(Column::new("sku").label("SKU").can_be_hidden(false))
        .column(
            Column::new("price")
                .label("Price")
                .sortable()
                .align(Alignment::Right)
                .format(|_, product: &Product| Value::from(format!("€ {:.2}", product.price))),
        )
        .default_sort("name")
        .per_page_options([10, 25, 50])
        .paginate(10)
        .render(&TableRequest::from_request(&request))
        .await?;

    Ok(inertia::render("Products/Index", props! { products => table }))
}
```

The Vue renderer also needs its translations. Share `translations()` from your Inertia middleware under the `vue_table_builder_table_translations` key, as `demo/src/http.rs` does.

### What it covers

- Columns with label, sortable, searchable, hideable, alignment, classes, boolean and a format closure
- Select, text, number and callback filters, select and callback filters with several values and presets, pinned filters and toggle filters
- Date and date range filters with presets, a display timezone and an end column for overlapping periods
- Global search and per-column search inputs, with terms split like PHP `str_getcsv` and a closure that normalizes the typed value
- Power search: `key:value` tokens in the global search for every filter, with lists, negation, number and date conditions and notices for tokens that do not apply
- Default sort, per-page options, length-aware pagination and prefixed query keys
- Totals: sum, count, average, min, max and callbacks, over every page of the filtered query or over the current page
- Row actions with per row visibility, disabled states, confirmations, icons, downloads, new tabs and Inertia visit options
- Bulk actions over selected rows or every row matching the filters, on a signed endpoint with per action authorization, confirmations, choices and buttons on the bar
- Selection presets that select the rows of the page matching a condition, such as "Select all unread"
- CSV export of every row matching the filters, search and sort, on a signed endpoint
- Reordering rows by dragging, on a signed endpoint that stores the new positions
- Inline editing of cells with text, select, number, checkbox and toggle editors, one cell or a batch at a time, on signed endpoints with per column authorization
- Tables built from a model query, with relation columns such as `supplier.name` that display, sort, search, filter and export
- Tables built from rows in memory, as PHP builds a table from a `Collection`, with search, totals, the empty state and the column toggle
- Column visibility from the query string, and a column toggle you can turn off
- Layout: a list, a grid of tiles or a spreadsheet, a layout toggle kept in the query string, a breakpoint below which the grid shows and a sticky first column
- Density, search placement, polling, the empty state, row classes, cell and head classes
- Links per column cell and per row, with a row link method
- English translations

### Layout and appearance

```rust
use tranquil_tools_table_builder::{
    Breakpoint, Column, Density, EmptyState, Layout, Method, RowClass, RowLink, SearchPlacement,
};

Table::for_query(db::table("products"))
    .name("products")
    .layout(Layout::Grid)
    .layout_toggle(true)
    .grid_below(Breakpoint::Md)
    .density(Density::Compact)
    .search_placement(SearchPlacement::Above)
    .poll(30)
    .empty_state(
        EmptyState::new()
            .title("No products")
            .filtered_title("No matching products"),
    )
    .row_class(|product: &Product| {
        RowClass::list(["row"])
            .when("opacity-60", product.active == 0)
            .when("text-red-600", product.stock == 0)
    })
    .column(Column::new("category").url(|product: &Product| {
        format!("/products?products_filter[category]={}", product.category)
    }))
    .row_link(
        RowLink::new(|product: &Product| format!("/products/{}/switch", product.id))
            .method(Method::Post),
    )
    .cell_class("py-1")
    .head_class("uppercase")
    .without_column_toggle()
```

- **Layout:** `layout(Layout::Grid)`, or `grid()`, renders tiles instead of rows, and `layout(Layout::Spreadsheet)`, or `spreadsheet()`, renders a grid of cells to edit with the keyboard, like the PHP package 1.22.0. `layout_toggle(true)` lets the user switch between the list and the grid. `layout_toggle_between([Layout::Table, Layout::Spreadsheet])` offers other layouts, without duplicates, and makes `render` return `Error::Definition` with fewer than two. The configured layout is always offered, first when the list leaves it out. The choice lives in the `layout` query key, prefixed like the other keys, such as `products_layout`. A value the toggle does not offer falls back to the configured layout, and without the toggle the query key is ignored. The props send `layout`, `defaultLayout`, `layoutToggle`, `layouts` (the offered layouts, or `[]` without the toggle), `gridBelow` and `stickyFirstColumn`.
- **Sticky first column:** `sticky_first_column(true)` keeps the first column in view while the table scrolls sideways.
- **Grid below a breakpoint:** `grid_below(Breakpoint::Md)` shows tiles below that breakpoint and the table from it, without a toggle. `grid_below(None)` turns it off again.
- **Density and search placement:** `density(Density::Compact)` asks for smaller padding and `search_placement(SearchPlacement::Above)` puts the global search on its own row. The props send `normal` and `inline` unless the table or the provider sets another value. `TableBuilderServiceProvider::default_density` and `default_search_placement` set it for every table rendered in the application. A table's own setting wins.
- **Per page options:** `TableBuilderServiceProvider::per_page_options([5, 10, 25, 50])` sets the options of every table that sets none with `per_page_options`, like `per_page_options` in the `table-builder` config of the PHP package. Without it the options are `10, 25, 50, 100`. A table's own `per_page_options` replaces them. The page size of `paginate(n)` is added to the options and they are sorted, as PHP does.
- **Default page size:** `TableBuilderServiceProvider::default_per_page(25)` sets the page size of `paginate_with_default()`, like `default_per_page` in the `table-builder` config of the PHP package. It is `25` without it. A page size that the options do not hold is added to them, and `paginate(n)` ignores it.
- **Pagination on a single page:** the renderer shows the pagination, with the number of results, also when all results fit on one page. `TableBuilderServiceProvider::hide_pagination_on_single_page(true)` hides it there for every table, like `TableBuilder::hidePaginationWhenResourceContainsOnePage()` in the PHP package 1.24.0. The props send it as `hidesPaginationOnSinglePage`.
- **Polling:** `poll(30)` sends `poll: 30`, so the renderer reloads the table every 30 seconds. Without it the props have no `poll` key. An interval of `0` makes `render` return `Error::Definition`.
- **Empty state:** `EmptyState` sets the title and description shown without rows, and the ones shown when filters or a search find nothing. A text that is not set is sent as `null`. A second `empty_state` replaces the first.
- **Row classes:** `row_class` gets each row and returns its classes, sent as `__class` on the row. A text such as `"muted"` is sent as is. `RowClass::list` and `when` send a list of class names, without empty names and false conditions. A row without classes gets no `__class`. A row that already has a `__class` field makes `render` return `Error::Definition`.
- **Column links:** `Column::url` returns the url a cell links to, or `None`. The props send `columnLinks`: per row a map of column key to url, with only the columns that link on that row, or `[]` when none does. An empty url and `"0"` are left out, as in PHP. Without any column url `columnLinks` is `[]`.
- **Row links:** `row_link(RowLink::new(...))` sends a url per row, or `null`, as `rowLinks`. `modal()`, `href()` and `new_tab()` set `rowLinkType` and `rowLinkTarget`, and `method` sets `rowLinkMethod`. A row link with another method than `Method::Get` that is a modal, an href or opens in a new tab makes `render` return `Error::Definition`.
- **Cell and head classes:** `cell_class` and `head_class` send `cellClass` and `headClass` for every cell and header.
- **Column toggle:** `without_column_toggle()`, or `column_toggle(false)`, hides the column toggle. The props send `columnToggle: true` only when the toggle is on and a column can be hidden.

### Search

```rust
use laravel::str::Str;
use tranquil_tools_table_builder::{Column, SearchInput, Table};

let table = Table::for_query(db::table("contacts"))
    .with_normalized_global_search(["name", "email"], |term: &str| term.squish())
    .column(
        Column::new("phone")
            .label("Phone")
            .searchable()
            .normalize_search(|term: &str| {
                term.chars()
                    .filter(|character| character.is_ascii_digit() || *character == '+')
                    .collect()
            }),
    )
    .search_input(
        SearchInput::new("city", ["city"]).normalize(|term: &str| term.trim().to_owned()),
    );
```

- **Global search:** `with_global_search(columns)` adds the search bar. `with_normalized_global_search(columns, normalize)` adds it with one normalizer for all its columns, like `withGlobalSearch(normalize:)` in PHP.
  `global_search_label(label)` sets the label of the global search, like `label` of `withGlobalSearch()` in PHP, whether it comes before or after the search is added. The label is `Search...` by default, and an empty label or `0` falls back to it, as PHP's `?:` does.
- **Column search:** `searchable()` adds a search input for the column. `normalize_search(normalize)` sets its normalizer, like `normalizeSearch:` in PHP. Without `searchable()` it does nothing. A phone column that keeps only digits finds `0612345678` for `06-12`.
- **Search inputs:** `SearchInput::new(key, columns)` with `normalize(normalize)` sets the normalizer of any search input, like `searchInput(normalize:)` in PHP.
- **What a normalizer gets:** the whole typed value, before it is split into terms, on query tables and on tables of rows. A search whose normalized value is empty, or holds only the characters PHP's `trim` removes, is skipped. A value of `0` is skipped before it is normalized, so a value that normalizes to `0`, such as `0-`, is still applied. The props send the value as typed.

### Power search

```rust
let table = table
    .with_global_search(["name", "email"])
    .global_search_syntax(true)
    .filter(Filter::select("status", [("active", "Active"), ("blocked", "Blocked")]))
    .filter(Filter::select("country_code", [("nl", "Netherlands"), ("be", "Belgium")]).search_key("country"))
    .filter(Filter::number("logins").column("login_count"))
    .filter(Filter::date("joined_at").search_key("joined"))
    .filter(Filter::text("internal_note").without_search_key());
```

- `global_search_syntax(true)` reads `key:value` tokens in the global search, such as `status:blocked country:nl,be -status:active logins:>2000 joined:>=2026-01-01 john`, like `withGlobalSearch(syntax: true)` in the PHP package 1.23.0. It works whether it comes before or after `with_global_search`. Without it nothing changes.
- `key:a,b` matches either value, `-key:value` excludes, `key:"two words"` quotes a value with spaces or commas. A quoted term such as `"status:open"`, a time such as `10:30` and a lone `-word` stay text.
- Tokens combine with AND, also the same key twice. The text left over goes to the global search over its columns, through the normalizer when there is one. Tokens apply next to the filter dropdowns: both apply.
- A key is the search key of a filter, by default its key. `search_key("country")` renames it and `without_search_key()` leaves the filter out of the syntax. A key holds letters, digits, underscores and dots and starts with a letter or an underscore, otherwise `render` returns `Error::Definition`, where PHP throws an `InvalidArgumentException`. Keys match ignoring case. When two filters have the same key, the later one wins. Other columns can never be searched this way.
- A select, toggle or callback filter matches an option key or label, ignoring case. A text filter matches like the filter itself. A number filter reads `42`, `=42`, `>`, `>=`, `<`, `<=` and `a..b`. A date or date range filter reads an ISO date, `today` and `yesterday` in the timezone of the filter, or UTC without one, with the same operators and ranges.
- An excluded select, text, number or date token also keeps the rows where the column is `NULL`, so `-status:active` keeps rows without a status. A relation key, such as `supplier.name` on a model table, keeps the rows without a matching related model. A toggle or callback filter is excluded around its callback, see [API differences](#api-differences-from-php).
- A token with an unknown key or value, or a number or date that does not parse, is ignored and the rest still applies. A token without a value, such as `status:`, is ignored without a notice. A callback filter without options accepts any value.
- A table of rows only searches the free text, as filters are not applied there either.
- The props send `searchSyntax` after `searchPlacement`: `null` without the syntax, otherwise `keys`, with `key`, `label`, `type` (`select`, `toggle`, `text`, `number` or `date`; a select or callback filter without options counts as `text`) and `options` per searchable filter, and `notices`, with the `token` and a `message` per ignored token. The message suggests the closest key or option when one is close enough, such as `Unknown filter "catgory". Did you mean "category"?`.
- The translations have the `search_syntax` group for the renderer and the notices.

A callback filter takes two hooks for the syntax, like `validateUsing` and `applyUsing` of `callbackFilter()` in the PHP package 1.23.0:

```rust
let table = table.filter(
    Filter::callback("company", Vec::<(&str, &str)>::new(), |query, value| {
        query.filter(col("company").contains(value))
    })
    .validate_using(|value| match value.strip_prefix('#') {
        Some(digits) if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) => Ok(()),
        _ => Err(Some("Use # and a number.".to_owned())),
    })
    .apply_using(|query, value, negated| {
        let id: i64 = value.trim_start_matches('#').parse().unwrap_or_default();

        if negated {
            return query.filter(col("id").ne(id));
        }

        query.filter(col("id").eq(id))
    }),
);
```

- `validate_using` gets a value that is not one of the options and returns `Ok(())` to accept it, `Err(Some(message))` for its own notice, or `Err(None)` for the notice `"value" is not a valid value for Label.`.
- `apply_using` gets the query, the value and whether the token is negated, and replaces the callback for tokens. The values of a list match either one, and excluded values all apply. A list without a minus runs as a subquery, as for the callback.
- Both hooks only change `Filter::callback` and `Filter::multiple_callback`. On other filters, a toggle filter included, they do nothing, as PHP's other filter builders do not take them.

### Select filters with several values

```rust
use laravel::db::col;
use tranquil_tools_table_builder::Filter;

let table = table
    .filter(
        Filter::select("status", [("open", "Open"), ("in_progress", "In progress"), ("closed", "Closed")])
            .multiple(true)
            .default_value("open,in_progress"),
    )
    .filter(Filter::multiple_callback(
        "skus",
        [("CH-100", "Chair"), ("DK-200", "Desk")],
        |query, _raw, skus| query.filter(col("sku").is_in(skus.to_vec())),
    ));
```

- `multiple(true)` on `Filter::select` or `Filter::callback` lets the renderer offer several values at once, like `multiple: true` of `selectFilter()` and `callbackFilter()` in the PHP package 1.17.0. Every filter sends `multiple`, `false` by default. On text and date filters `multiple` does nothing.
- The value stays one comma separated string in the query, such as `products_filter[status]=open,in_progress`. A default value can be comma separated too.
- The values are trimmed as PHP's `trim` does and matched case sensitively against the option keys. Unknown and empty values are dropped, and a value given twice counts once.
- A multiple select filter applies an `in (...)` condition on the known values, bound with the type of the option keys, also on a relation column such as `supplier.name`. Without any known value left it applies nothing.
- `Filter::multiple_callback(key, options, callback)` gets the query, the raw value and the known values as `&[String]`, like the third argument of a multiple `callbackFilter()` in PHP. It is not called when no value matches a known option. A `Filter::callback` with `multiple(true)` gets the raw value only and is skipped the same way. Without `multiple`, a callback filter is called with every value, known or not, as before.
- An option key with a comma can never be chosen, so a multiple filter with one makes `render` return `Error::Definition`, where PHP throws an `InvalidArgumentException`. A single value filter may have such a key.

### Presets of a multiple filter

```rust
let table = table.filter(
    Filter::select("status", [(1, "Open"), (2, "Waiting"), (7, "Review")])
        .multiple(true)
        .select_presets([("Action needed", vec![7, 1]), ("All open", vec![1, 2])]),
);
```

- `select_presets(presets)` on a multiple `Filter::select` or `Filter::callback` sends `presets`, a list of `label` and `values`, like `presets` of `selectFilter()` and `callbackFilter()` in the PHP package 1.18.0. The renderer offers each preset as a quick choice that sets the filter to exactly those values.
- The values are sent as strings, like the option keys, in their order and without duplicates. A label given twice keeps its first place and its last values, as a PHP array does.
- A preset needs a label and at least one value, and every value must be one of the option keys. Presets on a filter without `multiple(true)` or with any of those mistakes make `render` return `Error::Definition`, where PHP throws an `InvalidArgumentException`.
- On text, date and toggle filters `select_presets` does nothing. A date range filter keeps its own `presets`.
- The translations have `filters.presets` (`Quick filters`), `filters.only` (`Only`), `filters.only_option` (`Only :label`) and `filters.clear_all` (`Clear all`), like the PHP package 1.18.0.

### Pinned filters

- `pinned(true)` on any filter except a toggle filter sends `pinned: true` after `presets`, like `pinned` of the filter builders in the PHP package 1.19.0. The renderer shows the filter in the toolbar next to the search instead of in the filter dropdown. A filter that is not pinned sends no `pinned`.

### Toggle filters

```rust
let table = table.filter(
    Filter::toggle(
        "scope",
        [("all", "All bookings"), ("without_subscription", "Without subscription")],
        |query, value| match value {
            "without_subscription" => query.filter(col("subscription_id").is_null()),
            _ => query,
        },
    )
    .default_value("without_subscription"),
);
```

- `Filter::toggle(key, options, callback)` is a single choice filter the renderer shows as a segmented control in the toolbar, like `toggleFilter()` in the PHP package 1.20.0. It works like `Filter::callback` without a "no filter" option: it always has a value, and the callback is called with the chosen value, also with the default value.
- The default value is the first option unless `default_value` names another one. A value in the query that is not one of the options, an empty value or a list falls back to the default value.
- A toggle filter needs at least two options and a default value that is one of them. Otherwise `render` returns `Error::Definition`, where PHP throws an `InvalidArgumentException` at definition.
- `multiple`, `select_presets` and `pinned` do nothing on a toggle filter: PHP's `toggleFilter()` does not take them, and a toggle always sits in the toolbar.
- The props send it like a select filter, without the "no filter" option, plus `toggle: true` after `pinned` and `defaultValue`, the default option key as a string, after `toggle`, like the PHP package 1.20.1. Other filters send no `toggle` or `defaultValue`.

### Number filters

```rust
let table = table.filter(Filter::number("logins").label("Logins").column("login_count"));
```

- `Filter::number(key)` filters a numeric column on a range, like `numberFilter()` in the PHP package 1.23.0. Its value is `min..max` with either end optional, such as `products_filter[price]=10..50`, `10..` or `..50`, or a single number for an exact match.
- A bound is a number as PHP's `is_numeric` reads it, with a dot for decimals. A bound that is not a number is ignored, so `abc..50` keeps the rows up to `50` and `abc` adds no condition. A whole number binds as an integer, any other number as a float.
- `column` filters another column than the key. The props send the filter with `type: 'number'`, without options. The renderer shows two inputs labelled with the translations `filters.min` and `filters.max`.

### Date filters

```rust
use laravel::time::ToSpan;
use tranquil_tools_table_builder::{DateRangePreset, Filter};

let table = table
    .filter(Filter::date("released_on"))
    .filter(
        Filter::date_range("released")
            .column("released_on")
            .default_from("2026-01-01"),
    )
    .filter(
        Filter::date_range("period")
            .column("starts_at")
            .end_column("ends_at")
            .timezone("Europe/Amsterdam")
            .presets([
                DateRangePreset::today(),
                DateRangePreset::upcoming(),
                DateRangePreset::past().label("Before now"),
                DateRangePreset::this_week(),
                DateRangePreset::custom("fortnight", |now| {
                    let today = now.start_of_day().ok();
                    let until = today.as_ref().and_then(|today| today.checked_add(2.weeks()).ok());

                    (today, until)
                })
                .label("Next two weeks"),
            ])
            .default_preset("upcoming"),
    )
    .filter(
        Filter::date_range("availability")
            .column("available_from")
            .end_column("available_until")
            .date_only(true)
            .presets([DateRangePreset::upcoming(), DateRangePreset::past()]),
    );
```

- `Filter::date` reads `2026-10-05`. `Filter::date_range` reads `2026-10-01..2026-10-31`, and either end may be left out: `2026-10-01..` or `..2026-10-31`. `..` clears a default.
- A value that is not a real `Y-m-d` date, such as `2026-02-30` or `nonsense`, adds no condition.
- `end_column`, `presets`, `week_start`, `default_from`, `default_to` and `default_preset` only change `Filter::date_range`. On other filters they, like `column` on a select or text filter and `timezone` on any filter that is not a date filter, do nothing.
- `column` filters another column than the key. `end_column` matches records whose period overlaps the range: they start before the range ends and end after it starts, or have no end.
- `timezone` reads the dates in that timezone and compares the matching moments in UTC. Without a timezone, end column or preset, the filter compares dates.
- `date_only(true)` marks `date` columns, on `Filter::date` and `Filter::date_range`. The filter then compares days in the display timezone, never moments in UTC, for both `column` and `end_column`. Both ends of the range, of a preset too, are cut to the start of their day: `upcoming` counts today's rows and `past` leaves them out on every database, and a period ending today still overlaps `upcoming`.
- Presets are offered in the date range dropdown. The built-in presets are `today`, `upcoming`, `past`, `this_week`, `last_week`, `next_week`, `this_month`, `last_month`, `next_month` and `this_year`. Weeks start on Monday. `.week_start(Weekday::Sunday)`, with `laravel::time::Weekday`, starts them on another day. A custom preset gets the current time in the filter's timezone and returns the start and the end of its range, each optional.
- Presets read the time from `laravel::now()`, so a test can move it with `app.travel_to(...)`.
- An unknown timezone, a default preset that is not offered, or a custom preset key that is empty or contains `..` makes `render` return `Error::Definition`.

### Totals

```rust
use laravel::db::{Builder, col};
use serde_json::Value;
use tranquil_tools_table_builder::Total;

let table = table
    .total(Total::sum("price").format(|price| {
        let amount = price
            .as_f64()
            .or_else(|| price.as_str().and_then(|text| text.parse().ok()))
            .unwrap_or_default();

        Value::from(format!("€ {amount:.2}"))
    }))
    .total(Total::count("name").format_html(|count| format!("<em>{count} products</em>")))
    .total(Total::average("stock"))
    .total(Total::max("released_on"))
    .total(Total::sum("page_stock").column("stock").page_only())
    .total(Total::using("active", |query: Builder| async move {
        query.filter(col("active").eq(1)).count().await
    }))
    .total(Total::using_rows("skus", |rows: &[Product]| {
        rows.iter().map(|product| product.sku.as_str()).collect::<Vec<_>>().join(", ")
    }))
    .totals_label("Total");
```

- The props get `totals`: `{ "label": ..., "values": { key: value } }`, or `null` without a total. The renderer shows each value under the column with the same key.
- `sum`, `count`, `average`, `min` and `max` run on the filtered and searched query without its order and pagination, so they cover every page.
- `column` totals another column than the key. `count` counts rows and ignores the column.
- `page_only` totals the rows of the current page instead.
- `Total::using` gets the filtered query without its order and returns a future. `Total::using_rows` gets the rows of the current page.
- A total with the key of an earlier one replaces it in its place.
- `format` gets the value as JSON: a number, text, or `null` for an average, min or max of no rows. A decimal column can give text, see below. `format` changes the value and escapes text. `format_html` returns HTML that is sent as is. Text totals without a format are escaped too.
- Min and max work on number, text, date, date-time, time and PostgreSQL `timestamptz` columns. A `timestamptz` is sent in UTC. Fractions of a second are kept, such as `22:30:00.5`. Any other column type makes `render` return `Error::Definition` with the total, the column and the decode error, which names the SQL type. PostgreSQL has no min or max of a boolean, so there the database returns the error.
- An average over the filtered query runs two queries: a sum and a count of the non-null values.
- `render` returns `Error::Definition` for `Total::using(...).page_only()`, and for a page-only sum or average over a value that is not a number. Text that only starts with a number, such as `12abc`, is not a number.

### Row actions

```rust
use tranquil_tools_table_builder::{DEFAULT_ROW_ACTION_ICONS, Method, RowAction, Variant};

let table = table
    .default_row_action_icons(DEFAULT_ROW_ACTION_ICONS)
    .row_actions_icon_only(true)
    .row_action(
        RowAction::new("Edit")
            .url_for(|product: &Product| format!("/products/{}/edit", product.id))
            .icon_only(false),
    )
    .row_action(
        RowAction::new("Delete")
            .url_for(|product: &Product| format!("/products/{}", product.id))
            .method(Method::Delete)
            .variant(Variant::Destructive)
            .confirm_for(|product: &Product| format!("Delete {}?", product.name))
            .visible_when(|product: &Product| product.active)
            .disabled_because_of(|product: &Product| {
                (product.stock > 0).then(|| "Still in stock".to_owned())
            }),
    )
    .row_action(
        RowAction::new("Datasheet")
            .url_for(|product: &Product| format!("/products/{}/datasheet", product.id))
            .download_as("datasheet.pdf")
            .icon("file-text"),
    )
    .row_action(
        RowAction::new("Preview")
            .url_for(|product: &Product| format!("/products/{}/preview", product.id))
            .new_tab(),
    )
    .row_action(
        RowAction::new("Restock")
            .url_for(|product: &Product| format!("/products?restock={}", product.id))
            .replace(true)
            .preserve_state(true)
            .preserve_scroll(true)
            .only(["products"]),
    );
```

- The props get `rowActions`: one list per row, in the order of `data`, with the actions that are visible for that row. Without row actions it is an empty list.
- The key is the slug of the label, such as `edit`. `key(...)` sets another one. An action with the key of an earlier one replaces it in its place.
- `url` sets one url, `url_for` one per row. A closure may return `String` or `Option<String>`. An action whose url is `None` or empty is left out for that row.
- `visible` and `visible_when` hide an action. `disabled`, `disabled_because`, `disabled_when` and `disabled_because_of` send it disabled, with or without a reason the renderer shows.
- `confirm` and `confirm_for` ask a confirmation. The Vue renderer asks through the dialog registered with `registerConfirmHandler`, as `demo/resources/js/components/ConfirmDialog.vue` does, and otherwise through its own dialog. A closure that returns `None` or an empty string asks none for that row.
- `icon` and `icon_for` set an icon. `icon_only(true)`, or `row_actions_icon_only(true)` on the table, shows only the icon of an action that has one. `default_row_action_icons` gives actions without an icon a default by their key, and the `delete` icon to any action with `Method::Delete`. `DEFAULT_ROW_ACTION_ICONS` maps `edit` to `pencil` and `delete` to `trash-2`.
- `download` or `download_as(filename)` makes the renderer download the url. Only `Method::Get` can download.
- `new_tab()` makes the renderer open the url in a new tab as a plain link. The action then carries `newTab: true`, other actions leave it out. Only a `Method::Get` action without a download can open in a new tab. An empty `download_as("")` counts as no download.
- `replace`, `preserve_state`, `preserve_scroll` and `only` set the options of the Inertia visit the renderer makes for the action. The action then carries them under `visit`, only the ones that are set, such as `{"replace": true, "preserveScroll": false}`. Other actions leave `visit` out, and an empty `only` list counts as not set. An action that downloads or opens in a new tab makes no Inertia visit, so it cannot take them.
- Every action carries `rowKey`: the row key of its row, the same value as the row's `__key`. A row without a key sends its actions without it.
- `render` returns `Error::Definition` for an action without a url, for a download with another method than `Method::Get`, for a new tab action with another method than `Method::Get` or with a download, and for visit options on an action that downloads or opens in a new tab.

A row action points at a route of your application. Hiding it is not access control: check the same permission or policy in the handler of that route. To hide an action from users without the permission, check the policy before you define the table and capture the result or the user in `visible_when`:

```rust
let user = request.user::<User>().await?;

let table = table.row_action(
    RowAction::new("Edit")
        .url_for(|product: &Product| format!("/products/{}/edit", product.id))
        .visible_when(move |product: &Product| {
            user.as_ref().is_some_and(|user| ProductPolicy::update(user, product))
        }),
);
```

### Bulk actions

A table with bulk actions is defined by a type that implements `TableDefinition`, the counterpart of PHP's `AbstractTable`. The bulk action endpoint rebuilds the table from it, so the definition is registered with the `TableBuilderServiceProvider`:

```rust
use laravel::db::{self, col};
use laravel::http::Request;
use serde_json::{Map, Value};
use tranquil_tools_table_builder::{BulkAction, Table, TableDefinition};

pub struct ProductsTable;

impl TableDefinition for ProductsTable {
    type Row = Product;

    const NAME: &'static str = "ProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        let user = request.user::<User>().await?;
        let may_delete = user.as_ref().is_some_and(ProductPolicy::delete_any);

        Ok(products_table()
            .bulk_action(
                BulkAction::new("Delete selected")
                    .each(|product: Product, _choice| async move {
                        db::table("products").filter(col("id").eq(product.id)).delete().await?;

                        Ok(())
                    })
                    .confirm()
                    .confirm_text("This cannot be undone.")
                    .authorize(may_delete),
            )
            .bulk_action(
                BulkAction::new("Move to category")
                    .each(|product: Product, choice| async move {
                        db::table("products")
                            .filter(col("id").eq(product.id))
                            .update(db::values! { category: choice.unwrap_or_default() })
                            .await?;

                        Ok(())
                    })
                    .choices([("office", "Office"), ("kitchen", "Kitchen")])
                    .choices_label("Category"),
            ))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub async fn index(request: Request) -> laravel::Result<Page> {
    let table = ProductsTable.render(&request).await?;

    Ok(inertia::render("Products/Index", props! { products => table }))
}
```

```rust
// src/app.rs
use tranquil_tools_table_builder::TableBuilderServiceProvider;

Application::configure()
    .with_providers(|providers| {
        providers.add(TableBuilderServiceProvider::new().table::<ProductsTable>());
    })
```

- The provider registers `POST /table/bulk-action` in the `web` group. Every bulk action in the props carries a signed url to it.
- `each` runs for every selected row, in pages of 1000 ordered by the row key. `before` and `after` run once around it and get a `BulkSelection` with the posted `ids` and the `choice`. A callback returns `laravel::Result<()>`, and an error stops the action with that error. Rows handled before the error stay handled: wrap the work in a transaction yourself when it has to be all or nothing.
- The renderer posts `ids`: the selected row keys, or `["*"]` for every row matching the filters. With `["*"]` it may also post `state`, the query string of the table as the user sees it now.
- `confirm()` asks the renderer's default question, `confirm_with(question)` your own. `confirm_text`, `confirm_button` and `cancel_button` fill the dialog.
- `choices` lets the user pick a value in a dialog first. The value reaches the callbacks as `choice`. The endpoint only accepts a choice the action offers.
- `require_password()` and `require_password_field(name)` only send `requirePassword` to the renderer, as in PHP. It is not a security check: neither package checks a password on the endpoint, and the Vue renderer does not ask for one yet.
- `button(true)` shows the action as a button on the bulk actions bar instead of in its menu. Every bulk action sends `button`, `false` by default.
- `icon(name)` sends `icon`, a name the renderer resolves like a row action icon, such as `archive`. Every bulk action sends `icon`, `null` by default.
- `bulk_actions_always_visible(true)` keeps the bulk actions bar visible without a selection.
- `selection_noun(singular, plural)` on the table names the selected rows, such as `.selection_noun("product", "products")`, so the bar counts "1 product selected". The props send `selectionNoun`, `null` without one.
- `selection_preset(label, matches)` on the table adds a button to the bar that selects the rows of the current page `matches` returns `true` for, such as `.selection_preset("Select sold out", |product: &Product| product.stock == 0)`. The props send `selectionPresets`, a list of `key` and `label`, and each matching row carries `__selectionPresets`, the keys of the presets it matches. A row that matches none has no `__selectionPresets`. A row that already has a `__selectionPresets` field makes `render` return `Error::Definition`. `selection_preset_with_icon(label, icon, matches)` adds a preset with an icon. Every preset sends `icon`, `null` without one.
- A definition that needs data, such as the category a page shows, returns it from `signed_parameters` and reads it back in `from_signed_parameters`. The parameters are part of the signed url, so a user cannot swap them.
- `TableBuilderServiceProvider::new().signature_ttl(Duration)` changes how long a url stays valid, 720 minutes by default. `signatures_never_expire()` signs urls without an expiry.
- `without_routes()` leaves the routes to you, for example to add your own middleware. Register `tranquil_tools_table_builder::bulk_action` and `tranquil_tools_table_builder::reorder` as `POST` routes in the `web` group with `ValidateSignature`, and `tranquil_tools_table_builder::export` as a `GET` route in the `web` group without it (see [CSV export](#csv-export)).
- `render` returns `Error::Definition` for a table with bulk actions that is not rendered through `TableDefinition::render`, or whose definition is not registered with the provider. The provider fails to boot when two definitions share a `NAME`.

#### Security model

- **Signed urls:** the url of each bulk action is signed with the `APP_KEY` and expires after 720 minutes. The signature covers the table name, its signed parameters, the action key and the query of the page, so its filters, search and sort. A changed, unsigned or expired url gets `403`. `ValidateSignature` checks it, and the endpoint checks it again, so a route registered without the middleware stays protected.
- **The server rebuilds the table:** the endpoint finds the definition by the signed name, calls `from_signed_parameters` with the signed parameters and `table` with the request. Nothing in the request body picks the table, the action or its parameters.
- **Authorization:** decide in `table(&request)` whether the user may run an action, with your policy or permission, and pass the result to `BulkAction::authorize`. An action that is not authorized is left out of the props and the endpoint answers `403`. Hiding it is not the check: the endpoint rebuilds the table for the user who posts, so a url copied from another user's page is refused too. Gate on a permission or policy, never on a role name.
- **CSRF:** the route is in the `web` group, so `PreventRequestForgery` refuses a cross-site post without a token with `419`. The Vue renderer sends the `X-XSRF-TOKEN` header.
- **Which rows:** posted ids only select rows of the definition's own query: `row key IN (ids)` is added to that query, so ids outside it are left alone. Posted ids are not narrowed by the filters of the page, as in PHP. With `["*"]` the action runs on every row of that query that matches the filters and search of the signed page, or of the posted `state` when there is one.
- **`before` and `after` get the ids as posted:** only `each` is limited to the definition's query. Check the ids yourself before you use them in `before` or `after`, as in PHP.
- **Only a list holds `*`:** `["*"]` selects every row. A map such as `{"a": "*"}` or `ids[a]=*` is a list of ids, as PHP's strict `=== ['*']` treats it.
- **The posted state is not signed:** as in PHP, it replaces the sort and filter keys of the signed page query, and only those, so a user can choose other filters but never leave the definition's query. Put every restriction a user must not lift in the query of `table`, or in `authorize`.
- **Validation:** `ids` must be a non-empty list of at most 1000 row keys, `state` text, and `choice` one of the offered values. Anything else gets `422` with the errors, or a redirect back with the errors for a browser form.
- **Responses:** a request that expects JSON gets `{"performed": true}`. Other requests, Inertia visits included, are redirected back. An unknown table, undecodable parameters or an unknown action get `404`.

### CSV export

`Table::exportable` adds an export button. The renderer appends the filters, search and sort the user sees to the export url, and the endpoint streams every matching row as a CSV download. The export url is signed for the table definition, so the table needs a `TableDefinition` registered with the `TableBuilderServiceProvider`, as for bulk actions:

```rust
use laravel::db;
use serde_json::Value;
use tranquil_tools_table_builder::{Column, Export, Table, TableDefinition};

impl TableDefinition for ProductsTable {
    type Row = Product;

    const NAME: &'static str = "ProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        let user = request.user::<User>().await?;
        let may_export = user.as_ref().is_some_and(ProductPolicy::export);

        Ok(Table::for_query(db::table("products"))
            .name("products")
            .column(Column::new("name").label("Name").sortable())
            .column(
                Column::new("price")
                    .label("Price")
                    .format(|_, product: &Product| Value::from(format!("€ {:.2}", product.price)))
                    .export_as(|_, product: &Product| Value::from(product.price)),
            )
            .column(Column::new("internal_note").export(false))
            .exportable(
                Export::new()
                    .label("Download CSV")
                    .filename("products")
                    .authorize(may_export),
            ))
    }

    // from_signed_parameters as above
}
```

- The provider registers `GET /table/export` in the `web` group. The props send `export` as `{"label": "Export", "url": "…"}`, or `null` when the table is not exportable or the export is not authorized.
- The rows are the definition's query with the filters, search and sort of the request, without pagination, read with one database cursor and streamed as they come.
- The CSV starts with a UTF-8 byte order mark and a header row with the column labels. It is sent as `text/csv; charset=UTF-8`.
- **Columns:** every column, unless `export(false)` leaves it out. `Export::column(key)`, `labelled_column(key, label)` and `columns(keys)` pick the columns and their order instead. A key that is not a column exports that field of the row under a headline of its key.
- **Values:** `export_as` gives a column its own export value. Without it, a `format` value is exported as is, a `format_html` value as plain text without tags and with `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&nbsp;` and numeric entities decoded. A column without either exports the field of the row as it serializes.
- **Cells:** `null` is empty, `true` and `false` are `Yes` and `No`, a float is written as PHP casts it to text, with 14 significant digits. A list or object is joined with `, `. Text that looks like a decimal, such as `12.50`, gets the decimal separator.
- **Formula injection:** text that starts with `=`, `+`, `-`, `@`, a tab or a carriage return gets a leading `'`, unless it is a number such as `-12`, so a spreadsheet does not run it as a formula.
- **Separators:** the decimal separator is `.` and the delimiter `,`. `decimal_separator(",")` switches the delimiter to `;`, unless `delimiter` sets one. A field with the delimiter, a quote, a space, a tab or a line break is quoted, and quotes inside it are doubled.
- **Filename:** `filename` sets it, and `.csv` is added when it is missing. By default it is the table name as a slug with the date, such as `products-2026-10-18.csv`, or `export-…` for a table without a name.
- `url` sends your own url instead of the signed one, for an export you serve yourself.
- A table rendered with `Table::render` instead of its `TableDefinition` sends the label with a `null` url, as PHP does for a table without a table class, so the renderer shows no button.

#### Export security

- **Signed urls:** the export url is signed with the `APP_KEY` like a bulk action url and expires after the same `signature_ttl`. The signature covers the table name and its signed parameters only, because the renderer adds the filters, search and sort the user picks. A changed, unsigned or expired url gets `403`.
- **Not `ValidateSignature`:** that middleware would refuse the added table state, so the endpoint checks the signature itself and ignores every parameter except `table`, `params` and `expires`, as PHP's `ValidateExportSignature` does.
- **The server rebuilds the table:** as for bulk actions, the endpoint rebuilds the table from the signed name and parameters for the user who asks. The table state in the url can only narrow or sort the definition's query, never leave it.
- **Authorization:** `Export::authorize` takes the outcome of your policy or permission check. An unauthorized export is left out of the props and refused with `403`, also for a url copied from another user's page. A table without an export gets `404`.

### Reordering

`Table::reorderable` lets the user drag rows into a new order. The renderer posts the key of the dragged row and the key of the row it was dropped on to a signed url, and the endpoint stores the new positions in a column of the table's query. The url is signed for the table definition, so the table needs a `TableDefinition` registered with the `TableBuilderServiceProvider`, as for bulk actions:

```rust
use laravel::db;
use tranquil_tools_table_builder::{Column, Reorder, Table, TableDefinition};

impl TableDefinition for ProductsTable {
    type Row = Product;

    const NAME: &'static str = "ProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        let user = request.user::<User>().await?;
        let may_reorder = user.as_ref().is_some_and(ProductPolicy::reorder);

        Ok(Table::for_query(db::table("products"))
            .name("products")
            .column(Column::new("sort_order").label("Position").sortable())
            .column(Column::new("name").label("Name"))
            .default_sort("sort_order")
            .reorderable(Reorder::new().authorize(may_reorder)))
    }

    // from_signed_parameters as above
}
```

- The provider registers `POST /table/reorder` in the `web` group. The props send `reorder` as `{"column": "sort_order", "key": "id", "url": "…"}`, or `null` when the table is not reorderable or reordering is not authorized.
- `Reorder::new()` stores the positions in `sort_order`. `column` picks another integer column. `key` in the props is the table's `row_key`.
- The renderer only shows the drag handles while the table is sorted on the reorder column or not sorted at all, so sort the table on that column by default.
- The endpoint takes `id`, the key of the moved row, and `to`, the key of the row it is dropped on. The moved row takes the place of that row, and every row of the table's query is numbered `1`, `2`, `3` and on in its new order. Only rows whose position changes are written. A decimal column, which this crate reads as neither an integer nor a float on MySQL, is written for every row on each move.
- The current order is the reorder column ascending, then the orders of the table's query, then the table's default sort, then the row key, as in PHP. Rows that share a position, such as new rows that all have `0`, are numbered in that order on the first move. Rows without a position come first, and last on PostgreSQL, as an ascending `ORDER BY` puts them.
- The endpoint reads the rows in the order of the table's query, its default sort and its row key, and sorts them on the reorder column in memory with a stable sort, because Laravel Rust cannot put an order in front of the orders of a query.
- The positions are read with `lock_for_update` and written in one transaction on the default connection.
- `url` sends your own url instead of the signed one, for an endpoint you serve yourself. A table rendered with `Table::render` instead of its `TableDefinition` sends a `null` url, as PHP does for a table without a table class, so the renderer does not save the new order.

#### Reorder security

- **Signed urls:** the reorder url is signed with the `APP_KEY` and expires after the same `signature_ttl` as a bulk action url. The signature covers the table name and its signed parameters. A changed, unsigned or expired url gets `403`. `ValidateSignature` checks it, and the endpoint checks it again.
- **The server rebuilds the table:** the endpoint rebuilds the table from the signed name and parameters for the user who posts. Nothing in the request body picks the table or the column.
- **Authorization:** `Reorder::authorize` takes the outcome of your policy or permission check. An unauthorized table sends `reorder: null` and the endpoint answers `403`, also for a url copied from another user's page. A table without reordering gets `404`.
- **CSRF:** the route is in the `web` group, so a cross-site post without a token gets `419`.
- **Which rows:** both keys must belong to the rows of the definition's query, without the filters of the page, as in PHP. A key outside that query, such as a row of another category, gets `422` on `id` and nothing changes. Every update is limited to the definition's query and the row key, so a move can only renumber rows the table can show.
- **Validation:** `id` and `to` are required and must be text or an integer. Anything else gets `422` with the errors, or a redirect back with the errors for a browser form. The keys are compared as text with the stored keys, as PHP compares them, so they never reach the database.
- **Responses:** a request that expects JSON gets `{"reordered": true}`. Other requests, Inertia visits included, are redirected back. A move of a row onto itself answers the same without reading the rows, as in PHP.

### Inline editing

`Column::editable` lets the user change a cell in place, like `editable` of `column()` in the PHP package 1.21.0. The renderer posts the row key, the column and the new value to a signed url, so the table needs a `TableDefinition` registered with the `TableBuilderServiceProvider`. Editing is refused until the definition overrides `authorize_edit`, which returns `false` by default:

```rust
use tranquil_tools_table_builder::{Column, Editable, Table, TableDefinition};

impl TableDefinition for ProductsTable {
    type Row = Product;

    const NAME: &'static str = "ProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(db::table("products"))
            .name("products")
            .column(Column::new("name").editable(Editable::text().required()))
            .column(Column::new("category").editable(Editable::select([
                ("office", "Office"),
                ("kitchen", "Kitchen"),
            ])))
            .column(
                Column::new("stock").editable(
                    Editable::number()
                        .min(0.0)
                        .max(1000.0)
                        .can(|product: &Product| product.active == 1),
                ),
            )
            .column(Column::new("active").editable(Editable::toggle())))
    }

    async fn authorize_edit(&self, request: &Request, _column: &str) -> bool {
        request.user::<User>().await.ok().flatten().is_some()
    }

    // from_signed_parameters as above
}
```

- **Editors:** `Editable::text()`, `Editable::select(options)`, `Editable::number()` with `decimals`, `min`, `max` and `step`, `Editable::checkbox()` and `Editable::toggle()`. Every editor takes `placeholder`, `required()`, `rule(closure)` for an extra check that returns `Err(message)`, `can(closure)` to allow it per row and `save_using(closure)` to store the value itself.
- **Props:** a column sends `editable` after `boolean`: `type`, `options` (a list of `value` and `label`, values as strings), `decimals`, `min`, `max`, `step` and `placeholder`, or `null`. Every row the user may edit sends `__editable` after `__key`, a map of column key to the raw value of the cell, for the columns `authorize_edit` allows and whose `can` passes for that row. A row without its row key gets no `__editable`, and a row that already has a `__editable` field makes `render` return `Error::Definition`. The table sends `inlineEdit` after `reorder`, `{"url": "…"}`, or `null` when no column can be edited.
- **Only query tables:** a table built from rows, or rendered with `Table::render` instead of its definition, sends no `__editable` and `inlineEdit: null`, and the endpoint answers `500` for a table of rows, as PHP throws a `LogicException`.
- **Relation columns:** an editable column with a dotted key, such as `supplier.name`, needs `save_using`, otherwise `render` returns `Error::Definition`, where PHP's `column()` throws an `InvalidArgumentException`. Editors that cannot work, a select without options, a minimum above the maximum or a step of `0` or less, return `Error::Definition` too.
- **Saving:** without `save_using` the endpoint updates the column through the table's query and the row key. With it, the closure gets the row and the new value and stores it, for instance through a model with its events. The endpoint then reads the row again and answers `{"updated": true, "value": …, "display": …, "editable": …}`: the stored value, the cell as the table renders it and whether the row may still be edited. A row that left the table's query after the save is answered from the value that was saved. Requests that do not expect JSON are redirected back.
- **Validation:** the value is checked against its editor before anything is saved, with `422` on `value` when it does not fit, in the words Laravel uses: a select value must be one of the option keys, a number must be numeric, a whole number that fits in 64 bits without `decimals`, with at most `decimals` decimals otherwise, and within `min` and `max`, a checkbox or toggle must be `true`, `false`, `0` or `1`, and a text must be text. An empty value is `null`, or `false` for a checkbox or toggle, unless the editor is `required()`. The stored value is the option key with the type of the keys, a whole number, a number rounded to `decimals`, or a boolean.
- **Batches:** the spreadsheet layout saves several cells at once through `POST /table/update-cells`, with `changes`, a list of `id`, `column` and `value`. The endpoint asks `authorize_edit` once per column and answers `403` or `404` for the whole batch, as for one cell. It then reads every row of the batch with one query, checks every value and saves nothing when one is refused: the answer is `422` with the errors on `changes.{index}.value`, where a row `can` refuses gets `inline_edit.forbidden` and a row outside the query gets `inline_edit.not_found`. The cells are saved in one transaction, so a `save_using` that fails rolls back the cells saved before it. A JSON request gets `{"updated": true, "cells": [...]}`, every cell with its `id`, `column`, `value`, `display` and `editable`.
- **Batch limit:** a batch holds at most 500 changes. `TableBuilderServiceProvider::inline_edit_batch_limit` changes that, where PHP reads `table-builder.inline_edit.batch_limit`. A larger batch gets `422` on `changes`. `inlineEdit` sends the signed `batchUrl` and the `batchLimit` next to `url`.
- **Nullable editors:** an editor sends `nullable` after `placeholder`: `false` for a checkbox, a toggle and a `required()` editor, `true` otherwise.
- The translations have `inline_edit.edit` (`Edit :column`), `inline_edit.error`, `inline_edit.forbidden` and `inline_edit.not_found` for the renderer.

#### Inline edit security

- **Signed urls:** the url is signed like the reorder url, for the table name and its signed parameters, with the same `signature_ttl`. A changed, unsigned or expired url gets `403`.
- **Authorization:** the endpoint asks `authorize_edit(request, column)` before anything else and answers `403` when it refuses, also for a url copied from another user's page. A column that is not editable then gets `404`. A row whose `can` refuses gets `403`.
- **Which rows:** the row is read from the definition's query without the filters of the page, as in PHP. A key outside that query, or a key that does not have the type of the row key, gets `404`. The update is limited to that query and the row key.
- **Validation:** `id` is required and must be text or an integer, `column` is required and must be text, and `value` must be present, also as `null`. Anything else gets `422`.
- **CSRF:** the route is in the `web` group, so a cross-site post without a token gets `419`.

### Model tables and relation columns

`Table::for_model` builds a table from a model query, as PHP's `TableBuilder::for(Product::class)` does. A column, search input or filter with a dotted key, such as `supplier.name`, reads a column of a related model. Name each relation you use with `Table::relation`, which takes the name of the relation field and the relation method:

```rust
use laravel::model::{BelongsTo, model};
use serde_json::Value;
use tranquil_tools_table_builder::{Column, Filter, Table};

#[model]
pub struct Supplier {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub supplier_id: Option<i64>,

    #[belongs_to]
    pub supplier: BelongsTo<Option<Supplier>>,
}

pub fn products_table() -> Table<Product> {
    Table::for_model(Product::query())
        .relation("supplier", Product::supplier)
        .name("products")
        .with_global_search(["name", "supplier.name"])
        .filter(Filter::select("supplier.name", [("Contoso", "Contoso"), ("Globex", "Globex")]))
        .column(Column::new("name").label("Name").sortable())
        .column(
            Column::new("supplier.name")
                .label("Supplier")
                .sortable()
                .format(|name, _| match name {
                    Value::Null => Value::from("No supplier"),
                    name => name.clone(),
                }),
        )
}
```

- **Rows are models:** the rows are read with the model query's filters and connection, and the row key is the model's key. A row action or bulk action closure gets the model with its relations loaded.
- **One query per relation:** each relation loads with one query for the rows of the page, as PHP's eager loading does. The export loads them per 1000 rows, and a bulk action per page of 1000 rows.
- **Display:** the props send the related model under the relation's name, as PHP's `toArray` does, and the renderer reads `supplier.name` from it. A missing related model sends `null`. A formatted column writes its value into the related model, or into a new object when there is none, as PHP's `data_set` does.
- **Search and filters:** a dotted search column, select filter or text filter matches the rows whose related model matches, as PHP's `whereHas` does. Other columns of a model table are qualified with the model's table, as PHP's `qualifyColumn` does.
- **Sorting:** a sortable dotted column sorts on the related column, then on the model's key, so rows of one related model keep the same order on every page and database. A row without a related model sorts where the database puts `null`.
- **Export:** the export writes the related value. For a many relation, such as `HasMany`, it writes the values of every related model on their own line, as PHP does. The export of a model table is sorted on the model's key after the requested sort, as PHP's `lazy` export is.
- **Plain queries:** on a `Table::for_query` table, a dotted key is a column of a joined table in search, filters and sorting, as on a PHP query builder table. Display and export read the key as a nested value, so the row struct needs a nested field, such as `supplier: Supplier` with a `name`, for `supplier.name` to show.
- **Date filters:** a date filter on a dotted column compares that column as it is, as PHP does. A date filter on a relation column is not supported.

### Tables from rows

`Table::for_rows` builds a table from rows you already have, as PHP's `TableBuilder::for(collect([...]))` does. The rows need `Clone`. A `serde_json::Value` row works like a PHP array:

```rust
use serde_json::{Value, json};
use tranquil_tools_table_builder::{Column, EmptyState, Table, TableRequest, Total};

let contacts: Vec<Value> = vec![
    json!({ "id": 1, "name": "Jane Doe", "email": "jane@example.com", "calls": 12 }),
    json!({ "id": 2, "name": "Jan de Vries", "email": "jan@example.com", "calls": 3 }),
];

let props = Table::for_rows(contacts)
    .name("contacts")
    .with_global_search(["name", "email"])
    .column(Column::new("name").label("Name"))
    .column(Column::new("email").label("E-mail"))
    .total(Total::sum("calls"))
    .empty_state(EmptyState::new().title("No contacts"))
    .render(&TableRequest::from_request(&request))
    .await?;
```

It does what PHP does with a collection, no more:

- Search inputs keep the rows where one of their columns contains the value, ignoring ASCII case. They compare the raw value, before escaping, as text: a number as PHP writes it, `true` as `1`, `null` and `false` as empty text. The value is not split into terms, and a value of `0` is ignored, as PHP skips a falsy value. A normalizer runs on the value before it is compared, as described under [Search](#search).
- Filters and sorting are not applied. The props still send the requested filter values and mark the sorted column, as PHP does.
- The rows are not paginated: `pagination` is `null` and `paginate` makes `render` return `Error::Definition`, where PHP throws a `PaginationException`.
- Totals add up every row that matches the search. `Total::using` needs a query, so it makes `render` return `Error::Definition`. Use `Total::using_rows`.
- The row key is `id` unless `row_key` sets another one.
- The export writes the rows that match the search, in their own order.
- A bulk action runs none of its callbacks and answers as if it was performed, as PHP's `performBulkAction` returns for a table that is not built from a query.
- Reordering answers `500`, as PHP's `moveRow` throws for a table that is not built from a query.

### Behaviour matching `laravel-table-builder` 1.24.0

- A sort request only sorts on columns marked `sortable()`. A request for any other column falls back to the default sort, and the props mark that default column as `sorted`.
- Search inputs and text filters match `%`, `_` and `\` literally.
- A search value of `0` is ignored, for the global search and for every column search, as PHP skips a falsy value. The props still send `0` as the value.
- Select filters work on integer and boolean columns on every database, PostgreSQL included, with one value or several.
- Date filters build the same conditions as PHP: `whereDate` for plain dates, and `Y-m-d H:i:s` moments for a timezone, an end column or a preset. A moment drops its fractions of a second.
- Totals: a sum of no rows is `0`, an average, min or max of no rows is `null`. A page-only average of whole numbers that divides evenly is a whole number, as PHP's `/` gives.
- A float that is a whole number is sent as an integer, such as `13` for `13.0`, as PHP's `json_encode` does.
- Every query is built on the `laravel::db` query builder with bound parameters. Column names come from the table definition, never from the request.

## API differences from PHP

- **Named arguments become builders:** `Column::new("price").label("Price").sortable().align(Alignment::Right)`.
- **Relations are named:** PHP finds the relation of `supplier.name` by its method name. Rust cannot look a relation up by name, so `Table::relation("supplier", Product::supplier)` names it. Use the name the relation field serializes under, because the props and the renderer read the related model from there. A model table with a dotted key whose relation is not named returns `Error::Definition` from `render`, where PHP throws a `RelationNotFoundException`.
- **Relations load through the table:** the model query you pass to `Table::for_model` is read without its own `with`, so relations load only through `Table::relation`. Its filters and connection stay. Nested relations, such as `supplier.country.name`, and relations to the model's own table, such as `parent.name`, are not supported.
- **Sorting on a relation needs no package:** PHP needs `kirschbaum-development/eloquent-power-joins` and left joins the related table. Rust sorts on a subquery of the related column, so a row is never repeated. For a many relation it sorts on the smallest related value ascending and the largest descending, where PHP repeats the row for every related model. Rows of one related model are sorted on the model's key, where PHP leaves their order to the database.
- **Dotted keys always read nested values:** a column, row key or page-only total with a dotted key reads the value nested in the row, as PHP's `data_get` does. A serialized row field whose name has a dot cannot be read.
- **Free-form strings become enums:** alignment, breakpoints, layouts, densities and search placements are enums, so typos fail at compile time where PHP throws an `InvalidArgumentException`.
- **App defaults are on the provider:** PHP's static `TableBuilder::defaultDensity()` and `defaultSearchPlacement()` become `default_density` and `default_search_placement` on the `TableBuilderServiceProvider`, and `table-builder.per_page_options` and `table-builder.default_per_page` become `per_page_options` and `default_per_page` on it. `hidePaginationWhenResourceContainsOnePage()` becomes `hide_pagination_on_single_page`. A table rendered without the provider uses `normal` and `inline`.
- **Row links are a builder:** `RowLink::new(url)` with `modal`, `href`, `new_tab` and `method` replaces `rowLink($callback, modal:, href:, newTab:, method:)`, and `.modal()` replaces `rowModal`. The url closure returns a `String` or an `Option<String>`, so a row link is a url or `null`, where PHP sends whatever the callback returns.
- **Row classes are typed:** `row_class` returns a text or a `RowClass`. PHP's `['font-bold' => $condition]` becomes `RowClass::list([...]).when("font-bold", condition)`.
- **Cell and head classes are split:** `cell_class` and `head_class` replace `class($cell, $head)`.
- **The poll interval is checked in `render`:** an interval of `0` returns `Error::Definition` from `render`, where PHP's `poll(0)` throws.
- **Filter definitions are checked in `render`:** a toggle filter with fewer than two options or an unknown default value, and an invalid select preset, return `Error::Definition` from `render`, where PHP throws at definition.
- **Rows are typed:** a table is `Table<T: FromRow + Serialize>`.
  - Format closures get `&T` instead of `mixed`.
  - The JSON value types come from the struct. A `bool` field sends `true` where PHP on SQLite or MySQL sends `1`.
- **Number bounds are floats:** a number filter or token binds every bound as a float, also a whole number. Laravel Rust reuses a PostgreSQL statement with the parameter types of its first run, so a float bound after an integer bound of the same query would be read as an integer. A whole number above 2^53 loses precision.
- **No model casts:** PHP treats a column with a `date` or `immutable_date` cast as date only. Rust tables have no casts, so a date filter on a `date` column needs `.date_only(true)`. Without it, a preset, timezone or end column compares moments, as PHP does on a query without a model.
- **Closures must be thread-safe:** they need `Send + Sync + 'static`. Callback and toggle filters are `Fn(db::Builder, &str) -> db::Builder`, multiple callback filters `Fn(db::Builder, &str, &[String]) -> db::Builder`, `apply_using` is `Fn(db::Builder, &str, bool) -> db::Builder`, and search normalizers are `Fn(&str) -> String`.
- **Validators return a `Result`:** `validate_using` returns `Ok(())`, `Err(Some(message))` or `Err(None)`, where PHP's `validateUsing` returns `true`, a string or `false`. An empty message counts as `Err(None)`, as PHP treats an empty string.
- **The normalized global search is its own method:** `with_normalized_global_search(columns, normalize)` replaces `withGlobalSearch(columns:, normalize:)`, and `Column::normalize_search` replaces `column(normalizeSearch:)`. The label of `withGlobalSearch(label:)` becomes `global_search_label`.
- **The search syntax is a table setting:** `global_search_syntax(true)` replaces `withGlobalSearch(syntax: true)`, like `global_search_label`. It stays on when `with_global_search` is called again, where PHP turns it off with a new `withGlobalSearch()` without `syntax`.
- **Search keys are builders:** `search_key("country")` and `without_search_key()` replace `searchKey: 'country'` and `searchKey: false`. An invalid search key returns `Error::Definition` from `render`, where PHP throws while the table is defined.
- **No `parsedSearch()`:** the props carry the notices. The resolved tokens and the free text are not exposed, and the parser is not public, where PHP offers `SearchSyntax`, `NumberCondition` and `DateCondition`.
- **Callback tokens with several values or a minus use a subquery:** Laravel Rust cannot group the conditions a callback adds to a query, so `-scope:archived` and `scope:a,b` on a toggle or callback filter match `row key in (...)`, or `not in`, the table's query narrowed by the callback per value. PHP nests the callback in `where` or `whereNot`. A single value without a minus calls the callback on the query itself, as PHP does. A callback that adds no condition, such as the `all` option of a toggle, is skipped, as Laravel skips an empty nested `where`. The subquery needs the row key and a query that can be a subquery: on MySQL it cannot have a `limit`.
- **Date tokens read `today` in UTC** without a `timezone` on the filter, where PHP uses `app.timezone`.
- **Row action options are builders and enums:** `Method::Delete` and `Variant::Destructive` instead of strings. A row action takes `url` or `url_for`. PHP's `route:` option becomes `url_for` with `laravel::url::route`, which returns an error you turn into `None` or handle yourself.
- **Disabled closures are split:** `disabled_when` returns a `bool` and `disabled_because_of` an optional reason, where PHP lets one closure return either.
- **Row action defaults are per table:** PHP's static `TableBuilder::defaultRowActionsIconOnly()` and `defaultRowActionIcons()` become `row_actions_icon_only` and `default_row_action_icons` on each table. Build your tables from one function to share them.
- **Row action closures are synchronous:** `visible_when` and the other closures get `&T` and return at once. Resolve an async policy check before you define the table.
- **Table definitions replace table classes:** a `TableDefinition` with a `NAME` replaces PHP's `AbstractTable` subclass, and the provider's registry replaces the class name in the url. Each bulk action sends the `NAME` as `tableClass`.
- **Bulk action authorization is per action and hides the action:** PHP asks `authorizeBulkAction($request, $key)` on the endpoint only and still sends the action to the renderer. Rust takes `BulkAction::authorize(bool)`, leaves an unauthorized action out of the props and refuses it with `403`. A request for an action key the table does not have gets `404` before any authorization, where PHP authorizes first.
- **Bulk callbacks always get the choice:** `each` gets the row and an `Option<String>`, `before` and `after` a `BulkSelection`, with or without choices. They are async and return `laravel::Result<()>`.
- **The export takes its options from a builder:** `Export::new()` with `label`, `filename`, `columns`, `delimiter`, `decimal_separator` and `url` replaces `exportable(...)`. PHP's filename closure becomes a `filename` you build in `table(&request)`. The export columns take `export_as` and `export(false)`, as PHP's `exportAs:` and `export: false`.
- **Export authorization hides the button:** PHP asks `authorizeExport($request)` on the endpoint only and still sends the button. Rust takes `Export::authorize(bool)`, sends `export: null` when it is `false` and refuses the download with `403`.
- **No export config or locale:** PHP takes the delimiter and decimal separator from `table-builder.export` or from the app locale. Rust uses `.` and `,` unless the export sets them, as PHP does under the `en` locale.
- **Export values come from the serialized row:** PHP exports what the database returns. A `civil::DateTime` field exports `2026-10-10T22:30:00`, so use `export_as` or `format` to match PHP's `2026-10-10 22:30:00`, as `demo/src/products.rs` does. PHP writes a `DateTimeInterface` as a date, or a date and time; Rust rows have no such type.
- **Simpler HTML to text:** a `format_html` value decodes the common entities listed under [CSV export](#csv-export). PHP's `html_entity_decode` knows every HTML5 entity, such as `&euro;`. Tags are removed up to their closing `>`, quotes included, but HTML comments and `<?php ?>` blocks are not treated specially as PHP's `strip_tags` does.
- **A table without an export gets `404` before authorization:** the export is authorized on `Export`, so a table without one has nothing to authorize. PHP asks `authorizeExport` first and answers `403` before it checks for an export.
- **The download name is quoted:** Laravel Rust sends `attachment; filename="products-2026-10-18.csv"`, PHP sends it without quotes. Browsers save the same file.
- **Reordering takes its options from a builder:** `Reorder::new().column(...).url(...)` replaces `reorderable($column, url: ...)`.
- **Reorder authorization hides the drag handles:** PHP asks `authorizeReorder($request)` on the endpoint only and still sends the reorder config. Rust takes `Reorder::authorize(bool)`, sends `reorder: null` when it is `false` and refuses the move with `403`. A table without reordering gets `404` before any authorization, where PHP authorizes first.
- **Row keys are integers or text:** the endpoint reads the stored keys as integers, or as text when they are not. A key column of another type, such as a PostgreSQL `uuid`, cannot be reordered. Cast it in the query or use another row key.
- **Updates keep the table's query:** PHP writes the positions with a fresh query on the table. Rust writes them through the table's query and the row key, so a query with joins, a limit or a union cannot be reordered and the endpoint answers `500`.
- **The transaction is on the default connection:** a table on another connection is still reordered, but its reads and writes do not share the transaction.
- **Bulk action configuration is on the provider:** `signature_ttl`, `signatures_never_expire` and `without_routes` replace `table-builder.routes.signature_ttl` and `table-builder.routes.middleware`.
- **A layout toggle with its own layouts:** `layout_toggle_between(layouts)` replaces PHP's `layoutToggle([...])`, because a Rust method takes one type. A layout outside the known ones cannot be written in Rust, so only fewer than two layouts is a definition error.
- **Edit authorization is on the definition:** `TableDefinition::authorize_edit(request, column)` replaces PHP's `authorizeEdit(Request $request, string $column)`. It is async and returns `false` by default, as in PHP. Rust also asks it while the table renders, so a refused column sends no `__editable` cells.
- **Editors are builders:** `Editable::number().decimals(2).min(0.0).max(10.0).step(0.5)` replaces `Editable::number($decimals, $min, $max, $step)`. PHP's `rules()` takes Laravel validation rules, Rust takes `required()` and `rule(closure)`, which returns the message of a value it refuses. The editor messages are the English Laravel messages with the column label.
- **No model saves:** PHP fills the Eloquent model and saves it, so casts and model events run. Rust updates the column through the table's query and the row key, also on a model table. Use `save_using` to save through a model.
- **Row keys of the wrong type answer `404`:** the update endpoint reads one row of the table's query to learn whether the row key is a number or text, as the bulk action endpoint does. An id such as `"abc"` for a number key gets `404` without a query, where PHP asks the database.
- **A row that left the query after its save:** PHP sets the new value on the row it read and renders that. Rust renders the serialized row with the new value, so format closures get the row as it was read before the save.
- **At most 1000 ids:** a request with more ids gets `422`, as a form with more fields would hit PHP's `max_input_vars`. Use `["*"]` with filters for larger selections.
- **Posted row keys are checked against the key type:** the endpoint reads one row of the table's query to learn whether the row key is a number or text. For a number key, an id must be an integer, as a JSON number or as text such as `"12"` from a form. Anything else, such as `"abc"`, gets `422` on every database, where PHP lets the database compare it. For a text key, a number is matched as text. An id that is a list, an object or a boolean gets `422`, where PHP flattens it into the query.
- **Signed urls are encoded differently:** PHP sorts `expires` in with the other parameters and encodes a space as `%20`. Laravel Rust appends `expires` and encodes a space as `+`. Both validate on either side with the same `APP_KEY`.
- **Option lists are ordered pairs** such as `[("office", "Office")]`, not PHP arrays.
- **Option keys set the bound type:** a select filter binds the request value with the type of its option keys, because PostgreSQL does not compare an integer or boolean column with a text parameter. Use integer keys for an integer column, such as `[(1, "Active"), (0, "Inactive")]`, and `bool` keys for a boolean column. One text key makes the whole filter bind text, so do not mix key types.
- **A value of the wrong type matches no rows:** `active=abc` on an integer filter finds nothing on every database. PHP on MySQL casts `'abc'` to `0` and finds the inactive rows, and PHP on PostgreSQL throws.
- **The request is explicit:** `render` takes a `TableRequest`, built with `TableRequest::from_request(&request)`, instead of reading the global request.
- **The request is trimmed:** `TableRequest` trims every query value and turns an empty one into `null`, as Laravel's default `TrimStrings` and `ConvertEmptyStringsToNull` middleware do, and leaves those values out of the urls it builds. The table reads the same values as a PHP table behind that middleware. The endpoints read their body through Laravel Rust's own `TrimStrings` and `ConvertEmptyStringsToNull`, so a cell, a bulk action or a new order follows the middleware of your app. That `TrimStrings` trims whitespace only, where PHP's `Str::trim` also trims invisible characters such as a zero width space: a Laravel Rust gap.
- **Presets are values, not strings:** `DateRangePreset::today()` instead of `'today'`, and `DateRangePreset::custom(key, closure)` instead of a `key => fn` entry. A preset key that is not built in cannot be passed without a range. A second preset with the same key replaces the first in its place, as in PHP.
- **Date range defaults are builders:** `default_from`, `default_to` and `default_preset` instead of `defaultFrom:`, `defaultTo:` and `defaultPreset:`.
- **Definition errors come from `render`:** PHP throws while the table is defined. Rust returns `Error::Definition` from `render`, whether a filter value is present or not.
- **The application timezone is UTC:** Laravel Rust has no `app.timezone`, so a timezone filter compares moments in UTC, where PHP converts them to `app.timezone`. Store your date and time columns in UTC.
- **The week start is set per filter:** PHP takes the first day of the week from the Carbon locale, so with `en_US` its weeks start on Sunday. Rust starts on Monday, as PHP with `en`, unless the filter sets `week_start(Weekday::Sunday)`.
- **Timezones are IANA names** such as `Europe/Amsterdam`. PHP also accepts offsets such as `+02:00`. Dates must have a four-digit year.
- **Moments bind as typed date-times:** a preset that does not start at midnight on a `date` column, such as `upcoming`, excludes today's rows on every database. PHP on PostgreSQL binds a string that PostgreSQL reads as a date, so there it includes them.
- **No `display_timezone` config:** set `timezone(...)` on each date filter instead.
- **Date and time fields serialize with a `T`:** a `civil::DateTime` field sends `2026-10-10T22:30:00`, where PHP sends `2026-10-10 22:30:00`. Format the column to match, as `demo/src/products.rs` does.
- **Aggregates are constructors:** `Total::sum("price")`, `Total::average("stock")` and `Total::min("price")` instead of `total('price', 'avg')`. An unknown aggregate cannot be written.
- **Callbacks are split:** `Total::using` gets the query and is async. `Total::using_rows` gets `&[T]` and always totals the page. PHP passes either one to the same closure, depending on `pageOnly`.
- **Totals have the same JSON types on every database:** a sum, min or max of integers is an integer, of floats a float, and an average is a float. That is what PHP sends on SQLite. PHP on MySQL and MariaDB sends a sum of integers as a string such as `"204"`, and PHP on MySQL, MariaDB and PostgreSQL sends an average of an integer or decimal column as a decimal string such as `"2.3333"`. This crate computes an average as the sum divided by the count of non-null values, so it gives the SQLite result on every database instead of MySQL's four decimals.
- **Decimal columns:** a sum, min or max with a fraction is sent as a decimal string such as `"3.75"`, as PHP does on MySQL, MariaDB and PostgreSQL. A whole result, such as `100.00`, is sent as the integer `100`. On SQLite a decimal column holds floats, so this crate and PHP both send a float there.
- **Min and max of dates** send `2026-10-05` and `2026-10-05 22:30:00` on every database, as PHP on SQLite and MySQL. PHP on PostgreSQL adds the offset to a `timestamptz`, such as `+00`. Page-only totals read the serialized row, so a `civil::DateTime` field there gives `2026-10-05T22:30:00`.
- **Float sums differ per database:** SQLite adds floats with error compensation, MySQL, MariaDB and PostgreSQL do not, so a sum of a `double` column can differ in the last digit. PHP has the same difference. Format money totals to two decimals, or use a decimal column.
- **`LIKE` escaping uses `\`:** PHP escapes wildcards with `ESCAPE '!'`. This crate uses the `contains` condition of `laravel::db`, which escapes with `\`. Both match the same rows.

## Tests and parity

`tests/parity.rs` renders every scenario in `tests/fixtures/scenarios.json` through the Laravel Rust router. It compares the props with `tests/fixtures/php-props.json`, which the PHP package produced. The comparison includes object key order and every pagination URL. There are no differences. Both sides freeze the clock at 2026-10-18 23:30 UTC, so the date presets give the same ranges.

```shell
cargo test
```

The tests run on an in-memory SQLite database seeded from `tests/fixtures/products.seed.json` and `tests/fixtures/suppliers.seed.json`. Set `TEST_DATABASE_URL` to run them on MySQL, MariaDB or PostgreSQL. The user needs permission to create databases, because Laravel Rust creates a numbered copy per test:

```shell
TEST_DATABASE_URL=mysql://root:secret@127.0.0.1:3306/table_builder cargo test
TEST_DATABASE_URL=postgres://postgres:secret@127.0.0.1:5432/table_builder cargo test
```

The bulk action and export urls are the only normalized fields. For `bulkActions[*].url` the test first checks the signature of the PHP url and of the Rust url on the Rust endpoint, with the same `APP_KEY` the PHP fixture signs with: both must be valid at the frozen clock. For `export.url` it downloads both urls from the Rust export endpoint, which must answer `200`. It then drops `signature`, decodes the query and sorts it by parameter name, because PHP sorts `expires` in and encodes spaces as `%20`. Every other field is compared as is, including the `expires` value.

The parity test also downloads the export of the active products sorted by price and compares it byte for byte with `tests/fixtures/php-export.csv`, which the PHP package exported from the same table.

For `reorder.url` it checks both signatures the same way, on a `GET /table/reorder` test route.

`tests/bulk_actions.rs` covers the endpoint: posted ids, every row with the filters, search or posted state, choices and callbacks, text row keys, paging through more than 1000 rows, and the security checks: tampered, unsigned, expired and moved signatures, swapped parameters and tables, unauthorized users, ids outside the table's query and cross-site requests without a CSRF token. `tests/row_actions.rs` covers the row action behaviour the fixture cannot show. `tests/export.rs` covers the export endpoint: the rows of the filters, search and sort, escaping, signed parameters, tampered, unsigned, swapped and expired urls, unauthorized users and tables without an export. `tests/reorder.rs` covers the reorder endpoint: moves up and down, ties, text row keys, redirects, rows outside the table's query, unknown and invalid keys, and the security checks: tampered, unsigned, swapped, expired and moved signatures, cross-site requests without a CSRF token, unauthorized users and tables without reordering.

`tests/relations.rs` covers the relation columns of a model table: sorting, searching and filtering on the supplier, one query to load the suppliers of a page, a bulk action that gets products with their supplier, and the error for a dotted column without its relation.

`tests/inline_editing.rs` covers the inline edit endpoint and props: the raw values per row, columns `authorize_edit` refuses, a definition that does not override it, a table of rows, a relation column without `save_using`, text, select, number and toggle values with their validation, `save_using`, `403` for a refused column or row, `404` for rows outside the query and columns that cannot be edited, unsigned and malformed requests and a redirect for a browser form.

`tests/spreadsheet.rs` covers the batch endpoint: saving several cells, `422` per index for an invalid value, a refused row and a row outside the query, the rollback when a later save fails, `403` and `404` for the whole batch, the batch limit, empty, malformed and unsigned batches, a table of rows and the same number of queries for one cell or three.

The scenarios whose name starts with `editable_` render `/editable-products`, the products table with a text, select, number and toggle editor, a number editor that `can` allows on active rows only, and `authorize_edit` refusing the SKU column. The PHP fixture builds the same `EditableProductsTable`.

The scenarios whose name starts with `options_` render `/products-with-options`, the products table with every layout option: a grid with a layout toggle and `grid_below`, compact density, the search above, polling, the empty state, row classes, a column link, a `post` row link, cell and head classes and no column toggle. The PHP fixture builds the same `OptionsProductsTable`. `tests/table_options.rs` covers what the fixture cannot show: the defaults, the layout query key and its fallback, the defaults of the provider, the definition errors of polling, row links and selection presets, and dropped classes and links.

The scenarios whose name starts with `contacts_` render `/contacts`, a table built from the rows in `tests/fixtures/contacts.seed.json`: search ignoring case, a value with a space, raw values, a column search, the value `0`, a global search that collapses spaces and a phone search that keeps only digits, a normalized value that is empty or `0`, a sort and filter that are not applied, hidden columns and a page that is ignored. The PHP fixture builds the same `ContactsTable` from a collection. `tests/rows.rs` covers what the fixture cannot show: the export, bulk actions and reordering of rows, and the definition errors of pagination and query totals.

The scenarios whose name starts with `normalized_` render `/normalized-products`, the products table with a global search that collapses spaces and a name search that turns dashes into spaces: a quoted phrase with two spaces, a value that normalizes to nothing, the value `0` and a value that normalizes to `0`. The PHP fixture builds the same `NormalizedProductsTable`.

The scenarios whose name starts with `multiple_` render `/multiple-products`, the products table whose category, supplier and status filters take several values, with a multiple callback filter on the SKU: two values, unknown and differently cased values, no known value, a relation column, an integer column, combined filters and the callback with and without a known value. The PHP fixture builds the same `MultipleProductsTable`. `tests/filters.rs` covers what the fixture cannot show: the values a multiple callback gets, that it is not called without a known value, a comma separated default, the definition error of an option with a comma, and number filters: ranges with one or two ends, an exact number on another column, a decimal range and bounds that are not numbers.

The scenarios whose name starts with `toggle_` render `/toggle-products`, the products table with a pinned multiple category filter with presets, a pinned SKU text filter, a stock toggle with a default value and an activity toggle on integer options: the defaults, chosen values, unknown, empty and list values that fall back to the default, and a preset value next to a toggle. The PHP fixture builds the same `ToggleProductsTable`. The unit tests in `src/filter.rs` cover what the fixture cannot show: the definition errors of toggles and presets, and that a toggle ignores `multiple`, `select_presets` and `pinned`.

The scenarios whose name starts with `power_` render `/power-products`, the products table with the search syntax on, renamed supplier and status keys, a hidden stock select, number filters on the price and the stock, a stock level toggle, a callback filter on options and a callback filter with `validate_using` and `apply_using`: select, list, quoted, number and date tokens, `today` in the filter's timezone, negated relation, number and date tokens, toggle and callback tokens with and without a minus, the hooks, every kind of notice, tokens the syntax ignores, a token next to a dropdown filter and a hidden search key. The PHP fixture builds the same table as `PowerProductsTable`.

`tests/totals.rs` covers the totals behaviour the fixture cannot show: no totals, a replaced total, the query a callback gets and a page-only query callback.

`tests/power_search.rs` covers the search syntax on a model table, a plain query and a table of rows: select tokens on option keys and labels, lists, the same key twice, negation that keeps `NULL` rows and rows without a related model, text, number and date tokens, `today` in the filter's timezone, toggle and callback tokens with and without a minus, tokens next to the dropdown filters, a normalizer that only gets the free text, notices with and without a suggestion, renamed and hidden search keys, the definition error of an invalid search key, the `validate_using` and `apply_using` hooks with their notices and the `searchSyntax` props. The unit tests in `src/search_syntax.rs` and `src/number.rs` cover the tokenizer, the number and date conditions, the suggestions and the placeholders of the messages.

Set `PHP_PROPS_FILE` and `PHP_EXPORT_FILE` to compare with a second PHP fixture and export as well, such as the ones the pipeline just generated.

The CI pipeline generates the fixture from `tranquil-tools/laravel-table-builder` 1.24.0 first. It then runs `cargo fmt`, `cargo clippy` and the tests on SQLite, MySQL and PostgreSQL. Each test job compares with both the committed and the generated fixture.

### Regenerating the PHP fixture

`tests/fixtures/dump-php-props.php` builds the same table with the PHP package on an Eloquent `Product` model that belongs to a `Supplier`, and writes the props of every scenario. Run it from an empty directory with the PHP package, Testbench and `eloquent-power-joins` installed. The PHP package needs power joins to sort on the supplier column:

```shell
mkdir /tmp/php-fixture && cd /tmp/php-fixture
composer require orchestra/testbench tranquil-tools/laravel-table-builder:1.24.0 kirschbaum-development/eloquent-power-joins:4.3.6
php /path/to/laravel-table-builder-rust/tests/fixtures/dump-php-props.php
```

Without an argument it overwrites `tests/fixtures/php-props.json` and `tests/fixtures/php-export.csv`. Pass a path to write the props somewhere else: the export is written next to it as `php-export.csv`, or to a second path you pass.

The script sends every request through Laravel's default `TrimStrings` and `ConvertEmptyStringsToNull` middleware, as the request pipeline of a Laravel app does, so the fixture shows the values a real PHP table reads.

## Demo

`demo/` is a Laravel Rust + Inertia + Vue app. It shows the products table from `demo/src/products.rs`, the same definition the parity test uses, built from the `Product` model with a sortable, searchable Supplier column, its bulk actions and its Export button. It switches between a list and a grid, uses compact rows, dims inactive products, marks sold out ones red and links each category to the products of that category. `/products/order` shows the table from `demo/src/product_order.rs`, sorted by position, where you drag the products into a new order.

The demo needs `laravel-vue-table-builder` as a sibling checkout of this repository:

- `demo/vite.config.ts` resolves `@table-builder` to `../../laravel-vue-table-builder`. Set `VUE_TABLE_BUILDER_PATH` to use another location.
- `demo/resources/css/app.css` has a Tailwind `@source` pointing at that same sibling path. Edit it by hand when the package lives elsewhere.

```shell
cd demo
cp .env.example .env
cargo run -- key:generate
cargo run -- migrate --seed
npm install
npx vite build
cargo run -- serve
```

Then open `http://127.0.0.1:8000/products`, or `http://127.0.0.1:8000/products/order` to reorder the products.

## Laravel Rust gaps

- **`database` alone does not compile:** `laravel-rust` with only the `database` feature, as the package guide suggests, fails to build until a driver feature is enabled. That is why this crate has the `sqlite`, `mysql` and `postgres` features.
- **No Vue option:** `laravel new --rust` scaffolds React only. The Vue setup in `demo/` is hand-made.
- **No application timezone:** the clock of `laravel::now()` and the `is_today` style conditions use UTC, and there is no setting like PHP's `app.timezone`.
- **No class names to rebuild a table from:** PHP puts the table class in the bulk action url and resolves it from the container. Rust has no reflection, so the provider keeps a registry of `TableDefinition` types by `NAME`.
- **`chunk_by_id` only pages by integer keys:** the bulk action endpoint pages through the rows itself, ordered by the row key, so text keys such as a SKU or UUID work as in PHP.
- **Policies need the user type:** a package cannot call `request.can(...)` for the application's `User`, so bulk actions take the outcome of your policy check as a `bool`.
- **No grouped or negated query callbacks:** a `Builder` cannot be turned into a condition and has no `where_not(closure)`, so a negated callback token or one with several values runs as a subquery on the row key. To skip a callback that adds nothing, the table compares the debug output of the query before and after it.
- **A model query cannot be read as rows of another type:** a `Builder<M>` only returns `M` and has no public way to become a plain query. `Table::for_model` turns it into a plain query with `select_column("<table>.*")`, which drops the relations its `with` would load. The table then loads its named relations with `ModelList::load`.
- **Relations do not expose their keys:** the foreign key and owner key of a relation are private, so a table cannot join the related table as PHP's power joins do. Sorting runs a subquery on the related table that `exists_where` ties to the row.
- **`props!` keys are literal identifiers,** so a `const` such as `TRANSLATIONS_PROP` cannot be used as a prop name.
- **No generic model save:** a package cannot fill and save the application's model type from a column name, so the inline edit endpoint updates the table's query. `save_using` gets the row to save it through a model.

## Releasing

Releases are tagged on `main` without a `v`, such as `0.1.0`, after the version in `Cargo.toml` and the heading in `CHANGELOG.md` match. A tag matching `X.Y.Z` adds a manual `publish-crate` job to its pipeline. It fails when the tag differs from the `version` in `Cargo.toml` and otherwise runs `cargo publish --locked --features sqlite`. The `sqlite` feature is only there so the build that `cargo publish` runs compiles, see the Laravel Rust gaps.

Set a masked `CARGO_REGISTRY_TOKEN` CI/CD variable, from a crates.io token with the `publish-new` and `publish-update` scopes, before the first publish. Without it the job fails at the upload.

## License

MIT. See [LICENSE.md](LICENSE.md).
