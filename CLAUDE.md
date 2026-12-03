# Claude instructions

## Keep the PHP package in step

This crate is the Laravel Rust port of `tranquil-tools/laravel-table-builder`, in `/var/www/packages/laravel-table-builder`. Both render the same props for the Vue renderer.

- Every behaviour or payload change here gets the same change in the PHP package, as a follow-up merge request in that repository, and the other way round.
- The parity fixture is dumped from a released version of the PHP package. Bump that version when the PHP package changes, and keep the comparison at 0 differences.
- A difference that cannot be avoided (a Laravel Rust gap) is documented in the README, never left silent.
- Build with `nice -n 19 env CARGO_BUILD_JOBS=2 cargo ...` and run one build at a time: Rust builds make the development machine very slow.
