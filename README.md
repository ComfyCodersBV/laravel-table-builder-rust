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
- Global search and per-column search inputs, with terms split like PHP `str_getcsv`
- Default sort, per-page options, length-aware pagination and prefixed query keys
- Column visibility from the query string
- English translations

Not yet ported: date filters, totals, row and bulk actions, export, reorder, model queries and relation columns, layout, polling, density and the empty state.

### Behaviour matching `laravel-table-builder` 1.11.2

- A sort request only sorts on columns marked `sortable()`. A request for any other column falls back to the default sort, and the props mark that default column as `sorted`.
- Search inputs and text filters match `%`, `_` and `\` literally.
- Select filters work on integer and boolean columns on every database, PostgreSQL included.
- Every query is built on the `laravel::db` query builder with bound parameters. Column names come from the table definition, never from the request.

## API differences from PHP

- **Named arguments become builders:** `Column::new("price").label("Price").sortable().align(Alignment::Right)`.
- **Free-form strings become enums:** alignment and breakpoints are enums, so typos fail at compile time.
- **Rows are typed:** a table is `Table<T: FromRow + Serialize>`.
  - Format closures get `&T` instead of `mixed`.
  - The JSON value types come from the struct. A `bool` field sends `true` where PHP on SQLite or MySQL sends `1`.
- **Closures must be thread-safe:** they need `Send + Sync + 'static`. Callback filters are `Fn(db::Builder, &str) -> db::Builder`.
- **Option lists are ordered pairs** such as `[("office", "Office")]`, not PHP arrays.
- **Option keys set the bound type:** a select filter binds the request value with the type of its option keys, because PostgreSQL does not compare an integer or boolean column with a text parameter. Use integer keys for an integer column, such as `[(1, "Active"), (0, "Inactive")]`, and `bool` keys for a boolean column. One text key makes the whole filter bind text, so do not mix key types.
- **A value of the wrong type matches no rows:** `active=abc` on an integer filter finds nothing on every database. PHP on MySQL casts `'abc'` to `0` and finds the inactive rows, and PHP on PostgreSQL throws.
- **The request is explicit:** `render` takes a `TableRequest`, built with `TableRequest::from_request(&request)`, instead of reading the global request.
- **`LIKE` escaping uses `\`:** PHP escapes wildcards with `ESCAPE '!'`. This crate uses the `contains` condition of `laravel::db`, which escapes with `\`. Both match the same rows.

## Tests and parity

`tests/parity.rs` renders every scenario in `tests/fixtures/scenarios.json` through the Laravel Rust router. It compares the props with `tests/fixtures/php-props.json`, which the PHP package produced. The comparison includes object key order and every pagination URL. There are no differences.

```shell
cargo test
```

The tests run on an in-memory SQLite database seeded from `tests/fixtures/products.seed.json`. Set `TEST_DATABASE_URL` to run them on MySQL, MariaDB or PostgreSQL. The user needs permission to create databases, because Laravel Rust creates a numbered copy per test:

```shell
TEST_DATABASE_URL=mysql://root:secret@127.0.0.1:3306/table_builder cargo test
TEST_DATABASE_URL=postgres://postgres:secret@127.0.0.1:5432/table_builder cargo test
```

Set `PHP_PROPS_FILE` to compare with a second PHP fixture as well, such as one the pipeline just generated.

The GitLab pipeline generates the fixture from `tranquil-tools/laravel-table-builder` 1.11.2 first. It then runs `cargo fmt`, `cargo clippy` and the tests on SQLite, MySQL and PostgreSQL. Each test job compares with both the committed and the generated fixture.

### Regenerating the PHP fixture

`tests/fixtures/dump-php-props.php` builds the same table with the PHP package on a plain `DB::table()` query and writes the props of every scenario. Run it from an empty directory with the PHP package and Testbench installed:

```shell
mkdir /tmp/php-fixture && cd /tmp/php-fixture
composer require orchestra/testbench tranquil-tools/laravel-table-builder:1.11.2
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
- **`props!` keys are literal identifiers,** so a `const` such as `TRANSLATIONS_PROP` cannot be used as a prop name.

## License

MIT. See [LICENSE.md](LICENSE.md).
