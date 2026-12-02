# tranquil-tools-table-builder

A [Laravel Rust](https://laravel.com/rust/docs) port of the core of [`tranquil-tools/laravel-table-builder`](https://gitlab.comfycoders.nl/tranquil-tools/laravel-table-builder). Define a table in Rust: columns, filters, search, sorting and pagination. The crate turns it into the same Inertia props as the PHP package, so the unchanged Vue renderer [`laravel-vue-table-builder`](https://gitlab.comfycoders.nl/tranquil-tools/laravel-vue-table-builder) displays it.

## Installation

```shell
cargo add tranquil-tools-table-builder
```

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
- Select, text and callback filters
- Date and date range filters with presets, a display timezone and an end column for overlapping periods
- Global search and per-column search inputs, with terms split like PHP `str_getcsv`
- Default sort, per-page options, length-aware pagination and prefixed query keys
- Totals: sum, count, average, min, max and callbacks, over every page of the filtered query or over the current page
- Row actions with per row visibility, disabled states, confirmations, icons and downloads
- Column visibility from the query string
- English translations

Not yet ported: bulk actions, export, reorder, model queries and relation columns, layout, polling, density and the empty state.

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
- `end_column`, `presets`, `week_start`, `default_from`, `default_to` and `default_preset` only change `Filter::date_range`. On other filters they, like `column` and `timezone` on a select or text filter, do nothing.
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
    );
```

- The props get `rowActions`: one list per row, in the order of `data`, with the actions that are visible for that row. Without row actions it is an empty list.
- The key is the slug of the label, such as `edit`. `key(...)` sets another one. An action with the key of an earlier one replaces it in its place.
- `url` sets one url, `url_for` one per row. A closure may return `String` or `Option<String>`. An action whose url is `None` or empty is left out for that row.
- `visible` and `visible_when` hide an action. `disabled`, `disabled_because`, `disabled_when` and `disabled_because_of` send it disabled, with or without a reason the renderer shows.
- `confirm` and `confirm_for` ask a confirmation. Without a confirm handler the Vue renderer falls back to the browser's `window.confirm`, so register your own dialog with `registerConfirmHandler`, as `demo/resources/js/components/ConfirmDialog.vue` does. A closure that returns `None` or an empty string asks none for that row.
- `icon` and `icon_for` set an icon. `icon_only(true)`, or `row_actions_icon_only(true)` on the table, shows only the icon of an action that has one. `default_row_action_icons` gives actions without an icon a default by their key, and the `delete` icon to any action with `Method::Delete`. `DEFAULT_ROW_ACTION_ICONS` maps `edit` to `pencil` and `delete` to `trash-2`.
- `download` or `download_as(filename)` makes the renderer download the url. Only `Method::Get` can download.
- Every action carries `rowKey`: the row key of its row, the same value as the row's `__key`. A row without a key sends its actions without it.
- `render` returns `Error::Definition` for an action without a url, and for a download with another method than `Method::Get`.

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

### Behaviour matching `laravel-table-builder` 1.12.0

- A sort request only sorts on columns marked `sortable()`. A request for any other column falls back to the default sort, and the props mark that default column as `sorted`.
- Search inputs and text filters match `%`, `_` and `\` literally.
- Select filters work on integer and boolean columns on every database, PostgreSQL included.
- Date filters build the same conditions as PHP: `whereDate` for plain dates, and `Y-m-d H:i:s` moments for a timezone, an end column or a preset. A moment drops its fractions of a second.
- Totals: a sum of no rows is `0`, an average, min or max of no rows is `null`. A page-only average of whole numbers that divides evenly is a whole number, as PHP's `/` gives.
- A float that is a whole number is sent as an integer, such as `13` for `13.0`, as PHP's `json_encode` does.
- Every query is built on the `laravel::db` query builder with bound parameters. Column names come from the table definition, never from the request.

## API differences from PHP

- **Named arguments become builders:** `Column::new("price").label("Price").sortable().align(Alignment::Right)`.
- **Free-form strings become enums:** alignment and breakpoints are enums, so typos fail at compile time.
- **Rows are typed:** a table is `Table<T: FromRow + Serialize>`.
  - Format closures get `&T` instead of `mixed`.
  - The JSON value types come from the struct. A `bool` field sends `true` where PHP on SQLite or MySQL sends `1`.
- **No model casts:** PHP treats a column with a `date` or `immutable_date` cast as date only. Rust tables have no casts, so a date filter on a `date` column needs `.date_only(true)`. Without it, a preset, timezone or end column compares moments, as PHP does on a query without a model.
- **Closures must be thread-safe:** they need `Send + Sync + 'static`. Callback filters are `Fn(db::Builder, &str) -> db::Builder`.
- **Row action options are builders and enums:** `Method::Delete` and `Variant::Destructive` instead of strings. A row action takes `url` or `url_for`. PHP's `route:` option becomes `url_for` with `laravel::url::route`, which returns an error you turn into `None` or handle yourself.
- **Disabled closures are split:** `disabled_when` returns a `bool` and `disabled_because_of` an optional reason, where PHP lets one closure return either.
- **Row action defaults are per table:** PHP's static `TableBuilder::defaultRowActionsIconOnly()` and `defaultRowActionIcons()` become `row_actions_icon_only` and `default_row_action_icons` on each table. Build your tables from one function to share them.
- **Row action closures are synchronous:** `visible_when` and the other closures get `&T` and return at once. Resolve an async policy check before you define the table.
- **Option lists are ordered pairs** such as `[("office", "Office")]`, not PHP arrays.
- **Option keys set the bound type:** a select filter binds the request value with the type of its option keys, because PostgreSQL does not compare an integer or boolean column with a text parameter. Use integer keys for an integer column, such as `[(1, "Active"), (0, "Inactive")]`, and `bool` keys for a boolean column. One text key makes the whole filter bind text, so do not mix key types.
- **A value of the wrong type matches no rows:** `active=abc` on an integer filter finds nothing on every database. PHP on MySQL casts `'abc'` to `0` and finds the inactive rows, and PHP on PostgreSQL throws.
- **The request is explicit:** `render` takes a `TableRequest`, built with `TableRequest::from_request(&request)`, instead of reading the global request.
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

The tests run on an in-memory SQLite database seeded from `tests/fixtures/products.seed.json`. Set `TEST_DATABASE_URL` to run them on MySQL, MariaDB or PostgreSQL. The user needs permission to create databases, because Laravel Rust creates a numbered copy per test:

```shell
TEST_DATABASE_URL=mysql://root:secret@127.0.0.1:3306/table_builder cargo test
TEST_DATABASE_URL=postgres://postgres:secret@127.0.0.1:5432/table_builder cargo test
```

`tests/totals.rs` covers the totals behaviour the fixture cannot show: no totals, a replaced total, the query a callback gets and a page-only query callback.

Set `PHP_PROPS_FILE` to compare with a second PHP fixture as well, such as one the pipeline just generated.

The GitLab pipeline generates the fixture from `tranquil-tools/laravel-table-builder` 1.12.0 first. It then runs `cargo fmt`, `cargo clippy` and the tests on SQLite, MySQL and PostgreSQL. Each test job compares with both the committed and the generated fixture.

### Regenerating the PHP fixture

`tests/fixtures/dump-php-props.php` builds the same table with the PHP package on a plain `DB::table()` query and writes the props of every scenario. Run it from an empty directory with the PHP package and Testbench installed:

```shell
mkdir /tmp/php-fixture && cd /tmp/php-fixture
composer require orchestra/testbench tranquil-tools/laravel-table-builder:1.12.0
php /path/to/laravel-table-builder-rust/tests/fixtures/dump-php-props.php
```

Without an argument it overwrites `tests/fixtures/php-props.json`. Pass a path to write somewhere else.

## Demo

`demo/` is a Laravel Rust + Inertia + Vue app. It shows the products table from `demo/src/products.rs`, the same definition the parity test uses.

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

Then open `http://127.0.0.1:8000/products`.

## Laravel Rust gaps

- **`database` alone does not compile:** `laravel-rust` with only the `database` feature, as the package guide suggests, fails to build until a driver feature is enabled. That is why this crate has the `sqlite`, `mysql` and `postgres` features.
- **No Vue option:** `laravel new --rust` scaffolds React only. The Vue setup in `demo/` is hand-made.
- **No application timezone:** the clock of `laravel::now()` and the `is_today` style conditions use UTC, and there is no setting like PHP's `app.timezone`.
- **`props!` keys are literal identifiers,** so a `const` such as `TRANSLATIONS_PROP` cannot be used as a prop name.

## License

MIT. See [LICENSE.md](LICENSE.md).
