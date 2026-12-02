use laravel::db;
use laravel::time::civil::{Date, DateTime};
use laravel::time::{ToSpan, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tranquil_tools_table_builder::{Alignment, Column, DateRangePreset, Filter, Table};

#[derive(Debug, Clone, db::FromRow, Serialize, Deserialize)]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub sku: String,
    pub category: String,
    pub price: f64,
    pub stock: i64,
    pub active: i64,
    pub released_on: Option<Date>,
    pub starts_at: Option<DateTime>,
    pub ends_at: Option<DateTime>,
}

pub fn products_table() -> Table<Product> {
    Table::for_query(db::table("products"))
        .name("products")
        .with_global_search(["name", "sku"])
        .filter(Filter::select(
            "category",
            [
                ("office", "Office"),
                ("kitchen", "Kitchen"),
                ("garden", "Garden"),
            ],
        ))
        .filter(Filter::text("sku").label("SKU"))
        .filter(Filter::select("active", [(1, "Active"), (0, "Inactive")]).label("Status"))
        .filter(
            Filter::select("stock", [(0, "Out of stock"), (1, "Last one")])
                .without_no_filter_option(),
        )
        .filter(Filter::date("released_on"))
        .filter(
            Filter::date_range("released")
                .column("released_on")
                .default_from("2000-01-01")
                .presets([DateRangePreset::this_month()]),
        )
        .filter(
            Filter::date("starts_on")
                .column("starts_at")
                .timezone("Europe/Amsterdam"),
        )
        .filter(
            Filter::date_range("starts")
                .column("starts_at")
                .timezone("Europe/Amsterdam")
                .presets([
                    DateRangePreset::today(),
                    DateRangePreset::this_week(),
                    DateRangePreset::next_week(),
                ]),
        )
        .filter(
            Filter::date_range("scheduled")
                .column("starts_at")
                .presets([
                    DateRangePreset::today(),
                    DateRangePreset::upcoming(),
                    DateRangePreset::past(),
                    DateRangePreset::this_month(),
                ]),
        )
        .filter(
            Filter::date_range("period")
                .column("starts_at")
                .end_column("ends_at")
                .presets([
                    DateRangePreset::today(),
                    DateRangePreset::upcoming(),
                    DateRangePreset::past(),
                    DateRangePreset::this_week(),
                    DateRangePreset::last_week(),
                    DateRangePreset::next_week(),
                    DateRangePreset::this_month(),
                    DateRangePreset::last_month(),
                    DateRangePreset::next_month(),
                    DateRangePreset::this_year(),
                    DateRangePreset::past().label("Before now"),
                    DateRangePreset::custom("fortnight", |now| {
                        let today = now.start_of_day().ok();
                        let until = today
                            .as_ref()
                            .and_then(|today| today.checked_add(2.weeks()).ok());

                        (today, until)
                    })
                    .label("Next two weeks"),
                    DateRangePreset::custom("last_ten_days", |now| {
                        (now.checked_sub(10.days()).ok(), Some(now.clone()))
                    }),
                ]),
        )
        .filter(
            Filter::date_range("sunday_period")
                .column("starts_at")
                .end_column("ends_at")
                .week_start(Weekday::Sunday)
                .presets([
                    DateRangePreset::this_week(),
                    DateRangePreset::last_week(),
                    DateRangePreset::next_week(),
                ]),
        )
        .column(Column::new("name").label("Name").sortable())
        .column(Column::new("sku").label("SKU").can_be_hidden(false))
        .column(Column::new("category").label("Category"))
        .column(
            Column::new("price")
                .label("Price")
                .sortable()
                .align(Alignment::Right)
                .format(|_, product: &Product| Value::from(euro(product.price))),
        )
        .column(
            Column::new("stock")
                .label("Stock")
                .sortable()
                .align(Alignment::Right),
        )
        .column(Column::new("active").label("Active").boolean())
        .column(Column::new("released_on").label("Released"))
        .column(
            Column::new("starts_at")
                .label("Starts")
                .format(|_, product: &Product| stored(product.starts_at)),
        )
        .column(
            Column::new("ends_at")
                .label("Ends")
                .format(|_, product: &Product| stored(product.ends_at)),
        )
        .default_sort("name")
        .per_page_options([5, 10, 25])
        .paginate(5)
}

fn stored(moment: Option<DateTime>) -> Value {
    moment.map_or(Value::Null, |moment| {
        Value::from(moment.strftime("%Y-%m-%d %H:%M:%S").to_string())
    })
}

fn euro(amount: f64) -> String {
    let cents = (amount * 100.0).round() as i64;
    let whole = (cents / 100).to_string();

    let mut grouped = String::new();

    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }

        grouped.push(digit);
    }

    format!("€ {grouped},{:02}", cents % 100)
}
