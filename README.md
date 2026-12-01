# laravel-table-builder-rust (feasibility spike)

A port of the core of [`tranquil-tools/laravel-table-builder`](../laravel-table-builder) to [Laravel Rust](https://laravel.com/rust/docs) 0.1.0. It emits the same Inertia props as the PHP package, so the unchanged Vue renderer `laravel-vue-table-builder` displays it.

This is a spike: not published, no remote.

## Scope

- Columns with label, sortable, searchable, hideable, alignment, classes, boolean and a format closure
- Select, text and callback filters
- Global search and per-column search inputs (terms split like PHP `str_getcsv`)
- Default sort, per-page options, length-aware pagination, prefixed query keys
- Column visibility from the query string
- English translations, shared under `vue_table_builder_table_translations`

Filtering and sorting run through Spatie's [`spatie-laravel-query-builder`](https://crates.io/crates/spatie-laravel-query-builder) 0.1.0.

Not ported: date filters, totals, row and bulk actions, export, reorder, row links, polling, layout toggle, model queries and relation columns.

## Parity result

`tests/parity.rs` renders six query scenarios through the Laravel Rust router and compares them with props dumped from the PHP package. The comparison includes object key order and every pagination URL. **There are no differences.**

## Tests

```shell
cargo test
```

The tests use an in-memory SQLite database seeded from `tests/fixtures/products.seed.json`.

## Demo

`demo/` is a Laravel Rust + Inertia + Vue app. It shows the products table from `demo/src/products.rs`, the same definition the parity test uses.

The demo needs `laravel-vue-table-builder` as a sibling checkout in `/var/www/packages`:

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

## Regenerating the PHP fixture

`tests/fixtures/dump-php-props.php` builds the same table with the PHP package and writes the props of every scenario. Run it in a PHP Laravel app that has `tranquil-tools/laravel-table-builder` installed, against a throwaway SQLite database:

```shell
touch /tmp/fixture.sqlite
DB_CONNECTION=sqlite DB_DATABASE=/tmp/fixture.sqlite \
SEED_FILE=/path/to/laravel-table-builder-rust/tests/fixtures/products.seed.json \
SCENARIO_FILE=/path/to/laravel-table-builder-rust/tests/fixtures/scenarios.json \
OUT_FILE=/path/to/laravel-table-builder-rust/tests/fixtures/php-props.json \
php artisan tinker --execute "$(tail -n +3 /path/to/laravel-table-builder-rust/tests/fixtures/dump-php-props.php)"
```

`tail -n +3` strips the `<?php` opening tag, which tinker does not accept.

## API differences from PHP

- **Named arguments become builders:** `Column::new("price").label("Price").sortable().align(Alignment::Right)`.
- **Free-form strings become enums:** alignment and breakpoints are enums, so typos fail at compile time.
- **Rows are typed:** a table is `Table<T: FromRow + Serialize>`.
  - Format closures get `&T` instead of `mixed`.
  - The JSON value types come from the struct. A `bool` field sends `true` where PHP on SQLite or MySQL sends `1`.
- **Closures must be thread-safe:** they need `Send + Sync + 'static`. Callback filters are `Fn(db::Builder, &str) -> db::Builder`.
- **Option lists are ordered pairs** such as `[("office", "Office")]`, not PHP arrays.
- **Only sortable columns can be sorted.** PHP sorts by any configured column named in the query string.

## Laravel Rust 0.1.0 gaps found

- **`col("x").contains()` and `starts_with()` are documented but missing:** they exist only on typed model columns. With string column names, the port uses `like("%…%")`. That matches PHP, which does not escape `%` and `_` either.
- **The package guide's features do not compile alone:** `laravel-rust` with only `database` fails to build until a driver feature is enabled. This crate enables `database-sqlite` as a dev-dependency.
- **`spatie-laravel-query-builder` 0.1.0 pins `laravel-rust = "=0.1.0"`,** which blocks the 0.1.1–0.1.3 releases.
- **No Vue option:** `laravel new --rust` scaffolds React only. The Vue setup in `demo/` is hand-made.
- **`props!` keys are literal identifiers,** so a `const` cannot be used as a prop name.
