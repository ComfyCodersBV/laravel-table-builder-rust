# Changelog

All notable changes to `tranquil-tools-table-builder` will be documented in this file.

## 0.1.0 - 2026-12-02
* First release: a Laravel Rust port of the core of `tranquil-tools/laravel-table-builder`, with columns, select, text and callback filters, global and per-column search, sorting, pagination and column visibility.
  It renders the same props as the PHP package 1.12.0, so the Vue renderer `laravel-vue-table-builder` displays it unchanged.
* Sorting and filtering run on the `laravel::db` query builder with bound parameters. Column names come from the table definition only.
* A sort request only sorts on columns marked `sortable()`. Any other request falls back to the default sort, and the props mark that column as `sorted`.
* `%`, `_` and `\` in a search term or text filter value match literally.
* A select filter binds its value with the type of its option keys: text, integer or `bool`. Filters on integer and boolean columns work on PostgreSQL too, and a value of the wrong type matches no rows.
* Date and date range filters: `Filter::date` and `Filter::date_range` with `column`, `end_column` for overlapping periods, `timezone`, `default_from`, `default_to`, presets and `default_preset`.
  They filter and render the same props as the PHP package 1.12.0, and invalid dates add no condition.
* `DateRangePreset` offers the ten built-in presets of the PHP package and custom presets. Presets read the time from `laravel::now()`.
* Weeks start on Monday. `week_start` sets another first day per date range filter, such as Sunday as PHP has it under an `en_US` locale.
* `date_only(true)` on date and date range filters compares a `date` column by day in the display timezone, never as a moment in UTC, like `dateOnly` in the PHP package 1.12.0.
  The `upcoming` preset then counts today's rows and `past` leaves them out on every database. With an end column, a period ending today overlaps `upcoming`.
  Rust tables have no model casts, so only the flag marks a column date only.
* `render` returns `Error::Definition` for an unknown timezone, a default preset that is not offered, or an invalid custom preset key.
* Totals: `Total::sum`, `count`, `average`, `min`, `max`, `Total::using` with the filtered query and `Total::using_rows` with the rows of the page, added with `Table::total` and labelled with `totals_label`.
  They run on every page of the filtered and searched query, or on the current page with `page_only`, and render the same `totals` props as the PHP package 1.12.0.
* `format` and `format_html` format a total. Text is escaped unless `format_html` returns it.
* Totals send the same JSON types on every database, matching PHP on SQLite: integers for sums of integers and floats for averages, where PHP on MySQL, MariaDB and PostgreSQL sends decimal strings.
  A decimal column with a fraction is the exception: its sum, min or max is a decimal string on MySQL, MariaDB and PostgreSQL, as in PHP.
* Supports `laravel-rust` 0.1.4 and later 0.1 releases on SQLite, MySQL, MariaDB and PostgreSQL.
  The `sqlite`, `mysql` and `postgres` features enable a database driver when the crate is built on its own.
* Row actions: `RowAction` with a url per row, `Method`, `Variant`, confirmations, per row visibility, disabled states with a reason, icons, icon only actions and downloads, added with `Table::row_action`.
  They render the same `rowActions` props as the PHP package 1.12.0, including the `rowKey` of each row and the default icons of `default_row_action_icons`.
* `__key` holds the row key before the columns escape it, as in the PHP package, so a text row key with `&` or `<` matches its row.
