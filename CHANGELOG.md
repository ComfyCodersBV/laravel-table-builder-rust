# Changelog

All notable changes to `tranquil-tools-table-builder` will be documented in this file.

## 0.10.2 - 2026-12-22
* New translation `spreadsheet.open_row` (`Open row :number`), the label of the row number link in the spreadsheet of `tranquil-tools/laravel-vue-table-builder` 1.40, like the PHP package 1.24.1. The parity fixture is generated from the PHP package 1.24.1.

## 0.10.1 - 2026-12-22
* `TableBuilderServiceProvider::hide_pagination_on_single_page(true)` hides the pagination of every table when all results fit on one page, like `TableBuilder::hidePaginationWhenResourceContainsOnePage()` in the PHP package 1.24.0. The props send it as `hidesPaginationOnSinglePage` after `perPageOptions`, `false` by default.
* The props send `schemaVersion` `1.21`. The parity fixture is generated from the PHP package 1.24.0.

## 0.9.0 - 2026-12-22
* `Filter::number(key)` filters a numeric column on `min..max`, with either end optional, or on a single number, like `numberFilter()` in the PHP package 1.23.0. Decimals take a dot, and a bound that is not a number is ignored. `column` filters another column than the key. The props send it with `type: 'number'` and without options.
* A number filter or token binds every bound as a float, so PostgreSQL reads a decimal bound right after a whole one on the same query.
* The translations have `filters.min` (`Min`) and `filters.max` (`Max`) for the number range input of the renderer.
* Power search. `global_search_syntax(true)` reads `key:value` tokens in the global search and applies them as filters next to the filter dropdowns, like `withGlobalSearch(syntax: true)` in the PHP package 1.23.0. `key:a,b` lists values, `-key:value` negates and double quotes keep spaces and commas in a value. Tokens combine with AND, the values of a list with OR. The text left over goes to the global search, through its normalizer. Without the syntax nothing changes.
* Every filter takes `search_key(key)` to rename it in the syntax and `without_search_key()` to leave it out. A search key that the syntax cannot read makes `render` return `Error::Definition`.
* A select, toggle or callback token matches an option key or label ignoring case, a text token matches like the filter, a number token reads `42`, `=42`, `>`, `>=`, `<`, `<=` and `a..b`, and a date token reads an ISO date, `today` and `yesterday` in the filter's timezone with the same operators and ranges. A negated select, text, number or date token keeps the rows where the column is `NULL`, and a negated relation key keeps the rows without a matching related model. A toggle or callback token with a minus or several values matches the rows of the table's query narrowed by the callback.
* A token with an unknown key or value, or a number or date that does not parse, is ignored and the rest applies. A table of rows only searches the free text.
* The props send `searchSyntax` after `searchPlacement`: `null` without the syntax, otherwise the `keys` with `key`, `label`, `type` and `options` per searchable filter, and the `notices` with `token` and `message` per ignored token, with a suggestion of the closest key or option. The translations have the `search_syntax` group.
* Callback filters take `validate_using` and `apply_using` for the syntax, like `validateUsing` and `applyUsing` in the PHP package 1.23.0. `validate_using` accepts a value that is not one of the options, or refuses it with its own notice or with `"value" is not a valid value for Label.`. `apply_using` gets the query, the value and whether the token is negated, and replaces the callback for tokens.
* The props send `schemaVersion` `1.20`. The parity fixture is generated from the PHP package 1.23.0 and checks the search syntax on a products table with renamed and hidden search keys, number filters, a toggle and callback filters with hooks.
* The parity fixture now sends every request through Laravel's default `TrimStrings` and `ConvertEmptyStringsToNull` middleware, as a Laravel app does, and checks a date range and a date filter with an empty value.
* `TableRequest` trims every query value and turns an empty one into `null`, as Laravel's default `TrimStrings` and `ConvertEmptyStringsToNull` middleware do. A search of only spaces is ignored, `0 ` searches `0`, and the pagination and bulk action urls leave the emptied values out, as in PHP.
* The README says that the endpoints read their body through Laravel Rust's own `TrimStrings` and `ConvertEmptyStringsToNull`, and that its `TrimStrings` keeps the invisible characters PHP's `Str::trim` removes.

## 0.8.0 - 2026-12-22
* `spreadsheet()` and `Layout::Spreadsheet` render the table as a spreadsheet, like the PHP package 1.22.0. `layout_toggle_between(layouts)` offers other layouts than the list and the grid and makes `render` return `Error::Definition` with fewer than two. The configured layout is always offered, and a requested layout the toggle does not offer falls back to it.
* The props send `layouts` after `layoutToggle`, the offered layouts or `[]` without the toggle, and `stickyFirstColumn` after `gridBelow`, set with `sticky_first_column(true)`.
* The translations have `layout.spreadsheet` and the `spreadsheet` group for the renderer.
* New signed endpoint `POST /table/update-cells` saves a batch of cells, like the PHP package 1.22.0. It answers `403` or `404` for the whole batch when a column is refused or not editable, and `422` on `changes.{index}.value` for every refused value, row or key, saving nothing. It reads the rows of the batch with one query and saves the cells in one transaction. A JSON request gets `updated` and the `cells` with their `id`, `column`, `value`, `display` and `editable`.
* A batch holds at most 500 changes, changed with `TableBuilderServiceProvider::inline_edit_batch_limit`. `inlineEdit` sends the signed `batchUrl` and the `batchLimit` after `url`.
* An editor sends `nullable` after `placeholder`, `false` for a checkbox, a toggle and a `required()` editor.
* The props send `schemaVersion` `1.19`. The parity fixture is generated from the PHP package 1.22.0 and checks the signed `batchUrl`.

## 0.7.0 - 2026-12-22
* `Column::editable(editor)` lets the renderer change a cell in place, like `editable` of `column()` in the PHP package 1.21.0. `Editable::text()`, `Editable::select(options)`, `Editable::number()` with `decimals`, `min`, `max` and `step`, `Editable::checkbox()` and `Editable::toggle()`. An editor takes `placeholder`, `required()`, `rule(closure)` for an extra check, `can(closure)` to allow it per row and `save_using(closure)` to store the value itself.
* A column sends `editable` after `boolean`: `type`, `options` as a list of `value` and `label`, `decimals`, `min`, `max`, `step` and `placeholder`, or `null`. Every row the user may edit sends `__editable`, the raw value per editable column that `authorize_edit` allows and whose `can` passes. The props send `inlineEdit` after `reorder`, with the signed `url` of the new endpoint, or `null` when no column can be edited.
* `TableDefinition::authorize_edit(request, column)` decides per column and refuses by default, like `authorizeEdit()` of the PHP package.
* New signed endpoint `POST /table/update-cell` with `id`, `column` and `value`. It answers `403` when `authorize_edit` or `can` refuses, `404` for a column that is not editable or a row outside the definition's query, and `422` on `value` for a value its editor refuses. Without `save_using` it updates the column through the table's query. A JSON request gets `updated`, the new `value`, the rendered `display` and whether the row stays `editable`, other requests are redirected back.
* A checkbox or toggle stores `1` or `0` when the row holds the column as a number, as Laravel binds a boolean as an integer. An integer column on PostgreSQL refused the boolean.
* A table of rows sends no `__editable` and the endpoint answers `500` for it. An editable relation column without `save_using`, a select editor without options, a minimum above the maximum and a step of `0` or less make `render` return `Error::Definition`.
* The translations have `inline_edit.edit`, `inline_edit.error`, `inline_edit.forbidden` and `inline_edit.not_found`, like the PHP package 1.21.0.
* The props send `schemaVersion` `1.18`. The parity fixture is generated from the PHP package 1.21.0, with the `editable_` scenarios on a products table with editable columns.

## 0.6.1 - 2026-12-15
* A toggle filter sends `defaultValue` after `toggle`, the default option key as a string, like the PHP package 1.20.1. Other filters send no `defaultValue`.
* The parity fixture is generated from the PHP package 1.20.1.

## 0.6.0 - 2026-12-15
* `select_presets(presets)` on a multiple `Filter::select` or `Filter::callback` sends `presets`, a list of `label` and `values`, like `presets` of `selectFilter()` and `callbackFilter()` in the PHP package 1.18.0. The values are sent as strings like the option keys, without duplicates. Presets on a filter without `multiple(true)`, without a label, without values or with a value that is not an option key make `render` return `Error::Definition`.
* The translations have `filters.presets` (`Quick filters`), `filters.only` (`Only`), `filters.only_option` (`Only :label`) and `filters.clear_all` (`Clear all`), like the PHP package 1.18.0.
* `pinned(true)` on a filter sends `pinned: true` after `presets`, like `pinned` of the filter builders in the PHP package 1.19.0. A filter that is not pinned sends no `pinned`.
* `Filter::toggle(key, options, callback)` adds a single choice filter the renderer shows as a segmented control in the toolbar, like `toggleFilter()` in the PHP package 1.20.0. It has no "no filter" option, its default value is the first option unless `default_value` names another one, the callback is also called with the default value, and a value that is not one of its options falls back to the default value.
* A toggle filter with fewer than two options or a default value that is not one of them makes `render` return `Error::Definition`. `multiple`, `select_presets` and `pinned` do nothing on a toggle filter. The props send `toggle: true` after `pinned`, and no `toggle` on other filters.
* The props send `schemaVersion` `1.17`, as the PHP package 1.20.0 does. The parity fixture is generated from the PHP package 1.20.0, with the `toggle_` scenarios on a products table with a pinned multiple filter with presets, a pinned text filter and two toggle filters.

## 0.5.0 - 2026-12-08
* `multiple(true)` on `Filter::select` and `Filter::callback` lets a filter take several values, like `multiple` of `selectFilter()` and `callbackFilter()` in the PHP package 1.17.0. Every filter sends `multiple`, `false` by default. The value stays one comma separated string in the query, such as `products_filter[status]=open,in_progress`, and a default value can be comma separated too.
* A multiple select filter applies an `in (...)` condition on the values that are among its option keys, bound with the type of those keys, also on a relation column such as `supplier.name`. Values are trimmed and matched case sensitively, unknown values are dropped, and without any known value the filter applies nothing.
* `Filter::multiple_callback(key, options, callback)` adds a multiple callback filter whose closure gets the query, the raw value and the known values as `&[String]`, like the third argument of a multiple `callbackFilter()` in PHP. A multiple callback filter is not called when no value matches a known option. A callback filter without `multiple` is called as before.
* An option key with a comma on a multiple filter makes `render` return `Error::Definition`, as PHP throws an `InvalidArgumentException` for it.
* The props send `schemaVersion` `1.14`, as the PHP package 1.17.0 does. The parity fixture is generated from the PHP package 1.17.0, with the `multiple_` scenarios on a products table with multiple select filters and a multiple callback filter.

## 0.4.0 - 2026-12-07
* `paginate(0)` pages by the default page size, as PHP's `paginate(0)` does, instead of asking the database for pages of 0 rows.
* `TableBuilderServiceProvider::default_per_page(per_page)` sets the page size of `paginate_with_default()` for every table, like `default_per_page` in the `table-builder` config of the PHP package. It stays `25` without it. A page size that the per page options do not hold is added to them, and `paginate(n)` ignores it, as in PHP.
* `global_search_label(label)` on a table sets the label of the global search of `with_global_search` and `with_normalized_global_search`, like `label` of `withGlobalSearch()` in the PHP package. It works before or after the search is added, and an empty label or `0` keeps `Search...`, as `?:` does in PHP. The parity fixture labels the global search of the normalized products table.
* `TableBuilderServiceProvider::per_page_options(options)` sets the per page options of every table that sets none with `per_page_options`, like `per_page_options` in the `table-builder` config of the PHP package. Without it the options stay `10, 25, 50, 100`. A table's own options replace them, and the page size of `paginate(n)` is added, as in PHP.
* `Table::for_rows(rows)` builds a table from rows in memory, as `TableBuilder::for()` with a `Collection` in the PHP package does. Search inputs filter the rows ignoring ASCII case, totals add up the matching rows, the export writes them, and filters, sorting and pagination are not applied, as in PHP.
  `paginate` or a `Total::using` on such a table makes `render` return `Error::Definition`. A bulk action runs no callbacks and reordering answers `500`, as in PHP.
* Reordering numbers rows that share a position by the orders of the table's query before the default sort and the row key, as `ReorderRows` in the PHP package does. The endpoint reads the rows in the order of the query and sorts them on the reorder column in memory, because Laravel Rust cannot put an order in front of the orders of a query. Rows without a position come first, and last on PostgreSQL, as the database puts them.
* `with_normalized_global_search(columns, normalize)`, `SearchInput::normalize` and `Column::normalize_search` take a closure that transforms the typed search value before it is applied, like `normalize` of `withGlobalSearch()` and `searchInput()` and `normalizeSearch` of `column()` in the PHP package. It gets the whole value before it is split into terms, on query tables and on tables of rows. A search whose normalized value is empty or only whitespace that PHP's `trim` removes is skipped, and the props keep the value as typed. The parity fixture adds the `normalized_` scenarios on a products table with a normalized global and name search, and normalized searches on the contacts table.
* A search value of `0` is ignored on query tables too, for the global search and for every column search, as PHP skips a falsy search value. The props still send `0` as the value. The parity fixture adds the scenario `zero_global_search_is_ignored`.

## 0.3.0 - 2026-12-07
* `button(true)` on a bulk action sends `button: true`, so the renderer shows the action as a button on the bulk actions bar, like `button` of `bulkAction()` in the PHP package 1.15.0. Every bulk action sends `button`, `false` by default.
* `selection_preset(label, matches)` on a table sends `selectionPresets`, a list of `key` and `label`, and `__selectionPresets` on every row it matches, like `selectionPreset()` in the PHP package 1.15.0.
  A row that already has a `__selectionPresets` field makes `render` return `Error::Definition`.
* `icon(name)` on a bulk action sends `icon`, like `icon` of `bulkAction()` in the PHP package 1.16.0. Every bulk action sends `icon`, `null` by default.
* `selection_preset_with_icon(label, icon, matches)` adds a selection preset with an icon, like `icon` of `selectionPreset()` in the PHP package 1.16.0. Every entry of `selectionPresets` sends `icon`, `null` for a preset added with `selection_preset`.
* `selection_noun(singular, plural)` on a table sends `selectionNoun`, `singular` and `plural`, or `null` without one, like `selectionNoun()` in the PHP package 1.16.0. The renderer counts the selection with it, such as "1 product selected".
* The translations have `bulk_actions.selected_count` (`:count selected`), the shorter count of the bulk actions bar, like the PHP package 1.16.0.
* The props send `schemaVersion` `1.13`, as the PHP package 1.16.0 does. The parity fixture is generated from the PHP package 1.16.0, with a button action with an icon and a selection preset with an icon on the products table.

## 0.2.1 - 2026-12-04
* The README links to the docs on docs.comfycoders.nl.
* The README says that the Vue renderer asks a confirmation through its own dialog when no confirm handler is registered, not through `window.confirm`, and that each bulk action sends the table's `NAME` as `tableClass`, not the table props.

## 0.2.0 - 2026-12-04
* `replace`, `preserve_state`, `preserve_scroll` and `only` on a row action send the Inertia visit options under `visit`, only the ones that are set, like the same options of `rowAction()` in the PHP package 1.14.0.
  An action without them has no `visit` key. Visit options on an action that downloads or opens in a new tab make `render` return `Error::Definition`.
* The props send `schemaVersion` `1.11`, as the PHP package 1.14.0 does. The parity fixture is generated from the PHP package 1.14.0.

## 0.1.1 - 2026-12-04
* The crate metadata and the README link to the public GitHub repositories instead of the private GitLab ones, ahead of the first release on crates.io.

## 0.1.0 - 2026-12-02
* First release: a Laravel Rust port of the core of `tranquil-tools/laravel-table-builder`, with columns, select, text and callback filters, global and per-column search, sorting, pagination and column visibility.
  It renders the same props as the PHP package 1.13.0, so the Vue renderer `laravel-vue-table-builder` displays it unchanged.
* Sorting and filtering run on the `laravel::db` query builder with bound parameters. Column names come from the table definition only.
* A sort request only sorts on columns marked `sortable()`. Any other request falls back to the default sort, and the props mark that column as `sorted`.
* `%`, `_` and `\` in a search term or text filter value match literally.
* A select filter binds its value with the type of its option keys: text, integer or `bool`. Filters on integer and boolean columns work on PostgreSQL too, and a value of the wrong type matches no rows.
* Date and date range filters: `Filter::date` and `Filter::date_range` with `column`, `end_column` for overlapping periods, `timezone`, `default_from`, `default_to`, presets and `default_preset`.
  They filter and render the same props as the PHP package 1.13.0, and invalid dates add no condition.
* `DateRangePreset` offers the ten built-in presets of the PHP package and custom presets. Presets read the time from `laravel::now()`.
* Weeks start on Monday. `week_start` sets another first day per date range filter, such as Sunday as PHP has it under an `en_US` locale.
* `date_only(true)` on date and date range filters compares a `date` column by day in the display timezone, never as a moment in UTC, like `dateOnly` in the PHP package 1.12.0.
  The `upcoming` preset then counts today's rows and `past` leaves them out on every database. With an end column, a period ending today overlaps `upcoming`.
  Rust tables have no model casts, so only the flag marks a column date only.
* `render` returns `Error::Definition` for an unknown timezone, a default preset that is not offered, or an invalid custom preset key.
* Totals: `Total::sum`, `count`, `average`, `min`, `max`, `Total::using` with the filtered query and `Total::using_rows` with the rows of the page, added with `Table::total` and labelled with `totals_label`.
  They run on every page of the filtered and searched query, or on the current page with `page_only`, and render the same `totals` props as the PHP package 1.13.0.
* `format` and `format_html` format a total. Text is escaped unless `format_html` returns it.
* Totals send the same JSON types on every database, matching PHP on SQLite: integers for sums of integers and floats for averages, where PHP on MySQL, MariaDB and PostgreSQL sends decimal strings.
  A decimal column with a fraction is the exception: its sum, min or max is a decimal string on MySQL, MariaDB and PostgreSQL, as in PHP.
* Supports `laravel-rust` 0.1.4 and later 0.1 releases on SQLite, MySQL, MariaDB and PostgreSQL.
  The `sqlite`, `mysql` and `postgres` features enable a database driver when the crate is built on its own.
* Row actions: `RowAction` with a url per row, `Method`, `Variant`, confirmations, per row visibility, disabled states with a reason, icons, icon only actions, downloads and `new_tab`, added with `Table::row_action`.
  They render the same `rowActions` props as the PHP package 1.13.0, including the `rowKey` of each row and the default icons of `default_row_action_icons`.
* `new_tab()` on a row action sends `newTab: true`, so the renderer opens its url in a new tab as a plain link, like `newTab` in the PHP package 1.13.0.
  Only a `Method::Get` action without a download can open in a new tab. `render` returns `Error::Definition` for any other combination.
* The props send `schemaVersion` `1.10`, as the PHP package 1.13.0 does.
* `__key` holds the row key before the columns escape it, as in the PHP package, so a text row key with `&` or `<` matches its row.
* Bulk actions: `BulkAction` with async `each`, `before` and `after` callbacks, confirmations, choices and `requirePassword`, added with `Table::bulk_action`, and `bulk_actions_always_visible`.
  A table with bulk actions is a `TableDefinition` registered with the `TableBuilderServiceProvider`, which adds the `POST /table/bulk-action` endpoint in the `web` group. The props match the PHP package 1.13.0.
* Bulk action urls are signed with the `APP_KEY` and expire after 720 minutes, set with `signature_ttl` or `signatures_never_expire`. The signature covers the table, its signed parameters, the action and the page query. A changed, unsigned or expired url gets `403`, checked by `ValidateSignature` and again by the endpoint.
* The endpoint runs an action over the posted row keys within the definition's query, or over every row matching the filters and search of the signed page or of the posted `state`, as the PHP package does. It answers JSON requests with `{"performed": true}` and redirects other requests back.
* `BulkAction::authorize` takes the outcome of your policy or permission check. An unauthorized action is left out of the props and refused with `403`. Cross-site posts without a CSRF token get `419` from the `web` group.
* Text row keys, such as a SKU or UUID, work for bulk actions: the endpoint pages through the rows by the row key in pages of 1000.
* A query string is read up to its first 1000 variables, as PHP does with `max_input_vars`, so a long query or posted state cannot slow a request down.
* The bulk action endpoint accepts at most 1000 posted ids and answers more with `422`.
* Posted ids are checked against the type of the row key, so text for an integer key gets `422` instead of a database error on PostgreSQL.
* CSV export: `Table::exportable` with `Export` for the label, filename, columns, delimiter, decimal separator, url and authorization, and `export_as` and `export(false)` on columns.
  The provider adds the signed `GET /table/export` endpoint, which streams every row matching the filters, search and sort with the same header, values, escaping, formula guard and filename as the PHP package 1.13.0.
  The props send the same `export` label and url as PHP. An unauthorized export is left out of the props and refused with `403`.
* Reordering: `Table::reorderable` with `Reorder` for the column, url and authorization. The props send the same `reorder` column, key and url as the PHP package 1.13.0.
  The provider adds the signed `POST /table/reorder` endpoint, which moves a row to the position of another row and renumbers the rows of the definition's query in one transaction, as PHP does. It answers JSON requests with `{"reordered": true}` and redirects other requests back.
* The reorder endpoint refuses changed, unsigned or expired urls with `403`, cross-site posts without a CSRF token with `419`, and an unauthorized table with `403`. A key that is missing, not text or an integer, or outside the definition's query gets `422`.
* Model tables: `Table::for_model` builds a table from a model query. The rows are models, the row key is the model's key, and search and filter columns are qualified with the model's table, as in the PHP package. The export sorts on the model's key after the requested sort, as PHP's `lazy` export does.
* Relation columns: `Table::relation` names a relation, so columns, search inputs and select and text filters can use dotted keys such as `supplier.name`.
  They display, sort, search, filter and export like the PHP package 1.13.0. Each relation loads with one query per page, per 1000 exported rows and per page of a bulk action.
  Sorting on a relation column uses a subquery instead of a join, so the PHP package's `eloquent-power-joins` is not needed and a row is never repeated. Rows of one related model are sorted on the model's key.
* A model table with a dotted key whose relation is not named returns `Error::Definition`, where PHP throws a `RelationNotFoundException`.
* Dotted keys read and write nested values like `data_get` and `data_set`, for columns, the row key and page-only totals. The export of a many relation writes one value per line, as PHP does.
* Layout: `layout(Layout::Grid)` or `grid()`, `layout_toggle` with the `layout` query key and its fallback to the configured layout, and `grid_below`. The props send `layout`, `defaultLayout`, `layoutToggle` and `gridBelow` as the PHP package 1.13.0.
* `density` and `search_placement` on a table, with `default_density` and `default_search_placement` on the `TableBuilderServiceProvider` for every table. A table's own setting wins.
* `poll` sends the poll interval in seconds as `poll`. An interval of `0` returns `Error::Definition`.
* `empty_state` with `EmptyState` sends the titles and descriptions for a table without rows and for filters that find nothing.
* `row_class` gives a row a text or a list of classes as `__class`. Empty names and false conditions are dropped, and a row without classes gets no `__class`.
* `Column::url` links a cell per row. The props send `columnLinks` with only the columns that link on each row.
* `row_link` with `RowLink` sends a url per row as `rowLinks`, with `modal`, `href`, `new_tab` and a `method`. Only a `Method::Get` row link can be a modal, an href or open in a new tab: `render` returns `Error::Definition` for any other combination.
* `cell_class` and `head_class` send `cellClass` and `headClass`, and `without_column_toggle` turns the column toggle off.
