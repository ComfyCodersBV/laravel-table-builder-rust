use laravel::db::{self, Builder, col};
use laravel::http::Request;
use laravel::model::{BelongsTo, model};
use laravel::time::civil::{Date, DateTime};
use laravel::time::{ToSpan, Weekday};
use serde_json::{Map, Value};
use tranquil_tools_table_builder::{
    Alignment, BulkAction, Column, DEFAULT_ROW_ACTION_ICONS, DateRangePreset, Density, Export,
    Filter, Method, Reorder, RowAction, RowClass, Table, TableDefinition, Total, Variant,
};

#[model]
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
    pub ends_on: Option<Date>,
    pub sort_order: i64,
    pub supplier_id: Option<i64>,

    #[belongs_to]
    pub supplier: BelongsTo<Option<Supplier>>,
}

#[model]
pub struct Supplier {
    pub id: i64,
    pub name: String,
}

pub struct ProductsTable;

impl TableDefinition for ProductsTable {
    type Row = Product;

    const NAME: &'static str = "ProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(products_table()
            .bulk_action(
                BulkAction::new("Delete selected")
                    .each(|product: Product, _| async move {
                        db::table("products")
                            .filter(col("id").eq(product.id))
                            .delete()
                            .await?;

                        Ok(())
                    })
                    .confirm()
                    .confirm_text("This cannot be undone.")
                    .confirm_button("Delete")
                    .cancel_button("Keep")
                    .require_password_field("current_password"),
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
                    .confirm_with("Move the selected products?")
                    .choices([
                        ("office", "Office"),
                        ("kitchen", "Kitchen"),
                        ("garden", "Garden"),
                    ])
                    .choices_label("Category"),
            )
            .bulk_action(
                BulkAction::new("Deactivate")
                    .each(|product: Product, _| async move {
                        db::table("products")
                            .filter(col("id").eq(product.id))
                            .update(db::values! { active: 0 })
                            .await?;

                        Ok(())
                    })
                    .require_password()
                    .button(true)
                    .icon("archive"),
            )
            .bulk_action(
                BulkAction::new("Purge")
                    .each(|product: Product, _| async move {
                        db::table("products")
                            .filter(col("id").eq(product.id))
                            .delete()
                            .await?;

                        Ok(())
                    })
                    .authorize(false),
            )
            .bulk_actions_always_visible(true)
            .selection_noun("product", "products")
            .reorderable(Reorder::new()))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub fn products_table() -> Table<Product> {
    Table::for_model(Product::query())
        .relation("supplier", Product::supplier)
        .name("products")
        .with_global_search(["name", "sku", "supplier.name"])
        .filter(Filter::select(
            "category",
            [
                ("office", "Office"),
                ("kitchen", "Kitchen"),
                ("garden", "Garden"),
            ],
        ))
        .filter(Filter::text("sku").label("SKU"))
        .filter(
            Filter::select(
                "supplier.name",
                [
                    ("Northwind", "Northwind"),
                    ("Contoso", "Contoso"),
                    ("Globex", "Globex"),
                ],
            )
            .label("Supplier"),
        )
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
        .filter(
            Filter::date("released_in_new_york_on")
                .column("released_on")
                .timezone("America/New_York")
                .date_only(true),
        )
        .filter(
            Filter::date_range("release_window")
                .column("released_on")
                .date_only(true)
                .presets([
                    DateRangePreset::upcoming(),
                    DateRangePreset::past(),
                    DateRangePreset::custom("next_36_hours", |now| {
                        (
                            now.checked_add(3.hours()).ok(),
                            now.checked_add(36.hours()).ok(),
                        )
                    }),
                ]),
        )
        .filter(
            Filter::date_range("released_in_new_york")
                .column("released_on")
                .timezone("America/New_York")
                .date_only(true),
        )
        .filter(
            Filter::date_range("release_run")
                .column("released_on")
                .end_column("ends_on")
                .date_only(true)
                .presets([DateRangePreset::upcoming(), DateRangePreset::past()]),
        )
        .layout_toggle(true)
        .density(Density::Compact)
        .row_class(|product: &Product| {
            RowClass::none()
                .when("opacity-60", product.active == 0)
                .when("text-red-600", product.stock == 0)
        })
        .selection_preset_with_icon("Select sold out", "list-checks", |product: &Product| {
            product.stock == 0
        })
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
                .confirm_for(|product: &Product| format!("Delete {}?", product.name))
                .variant(Variant::Destructive)
                .visible_when(|product: &Product| product.active == 1)
                .disabled_because_of(|product: &Product| {
                    (product.stock > 10).then(|| "Still in stock".to_owned())
                }),
        )
        .row_action(
            RowAction::new("Archive")
                .url("/products/archive")
                .method(Method::Post)
                .confirm("Archive this product?")
                .variant(Variant::Secondary)
                .disabled_when(|product: &Product| product.category == "garden")
                .icon_for(|product: &Product| {
                    (product.category == "office").then(|| "archive".to_owned())
                }),
        )
        .row_action(
            RowAction::new("Export")
                .url_for(|product: &Product| {
                    (product.category != "garden")
                        .then(|| format!("/products/{}/export", product.id))
                })
                .key("download")
                .download_as("product.csv")
                .icon("download"),
        )
        .row_action(
            RowAction::new("Datasheet")
                .url_for(|product: &Product| format!("/products/{}/datasheet", product.id))
                .confirm_for(|product: &Product| {
                    if product.stock == 0 {
                        "Out of stock, open anyway?".to_owned()
                    } else {
                        String::new()
                    }
                })
                .download(),
        )
        .row_action(
            RowAction::new("Remove")
                .url("/products/remove")
                .method(Method::Delete)
                .visible_when(|product: &Product| product.stock == 0),
        )
        .row_action(
            RowAction::new("Pause")
                .url("/products/pause")
                .disabled_because("Paused for stocktaking")
                .variant(Variant::Ghost),
        )
        .row_action(
            RowAction::new("Preview")
                .url_for(|product: &Product| format!("/products/{}/preview", product.id))
                .icon("external-link")
                .new_tab(),
        )
        .row_action(
            RowAction::new("Restock")
                .url_for(|product: &Product| format!("/products?restock={}", product.id))
                .replace(true)
                .preserve_state(true)
                .preserve_scroll(true)
                .only(["products"]),
        )
        .column(Column::new("name").label("Name").sortable())
        .column(Column::new("sku").label("SKU").can_be_hidden(false))
        .column(
            Column::new("category")
                .label("Category")
                .url(|product: &Product| {
                    format!("/products?products_filter[category]={}", product.category)
                }),
        )
        .column(
            Column::new("supplier.name")
                .label("Supplier")
                .sortable()
                .format(|name, _| match name {
                    Value::Null => Value::from("No supplier"),
                    name => name.clone(),
                }),
        )
        .column(
            Column::new("price")
                .label("Price")
                .sortable()
                .align(Alignment::Right)
                .format(|_, product: &Product| Value::from(euro(product.price)))
                .export_as(|_, product: &Product| Value::from(product.price)),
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
                .format(|_, product: &Product| stored(product.ends_at))
                .export(false),
        )
        .total(
            Total::sum("price")
                .format(|price| Value::from(euro(price.as_f64().unwrap_or_default()))),
        )
        .total(Total::sum("stock"))
        .total(Total::count("name").format_html(|count| format!("<em>{count} products</em>")))
        .total(Total::average("average_stock").column("stock"))
        .total(Total::min("cheapest").column("price"))
        .total(Total::max("most_stock").column("stock"))
        .total(
            Total::max("sku")
                .format(|sku| Value::from(format!("<b>{}</b>", sku.as_str().unwrap_or_default()))),
        )
        .total(Total::max("released_on"))
        .total(Total::using("active", |query: Builder| async move {
            query.filter(col("active").eq(1)).count().await
        }))
        .total(Total::sum("page_stock").column("stock").page_only())
        .total(Total::sum("page_price").column("price").page_only())
        .total(
            Total::average("page_average_stock")
                .column("stock")
                .page_only(),
        )
        .total(Total::min("page_cheapest").column("price").page_only())
        .total(Total::using_rows("skus", |rows: &[Product]| {
            rows.iter()
                .map(|product| product.sku.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }))
        .totals_label("Total")
        .default_sort("name")
        .per_page_options([5, 10, 25])
        .paginate(5)
        .exportable(Export::new())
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
