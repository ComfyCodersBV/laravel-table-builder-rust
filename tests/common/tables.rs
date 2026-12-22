#![allow(dead_code)]

use std::sync::Mutex;

use laravel::db::{self, col};
use laravel::http::{Json, Request, Response};
use laravel::str::Str;
use serde_json::{Map, Value, json};
use tranquil_tools_table_builder::{
    Alignment, Breakpoint, BulkAction, BulkSelection, Column, Density, Editable, EmptyState,
    Export, Filter, Method, Reorder, RowAction, RowClass, RowLink, SearchPlacement, Table,
    TableDefinition, TableRequest, Total, bulk_action, reorder,
};

use super::{Product, ProductsTable};

pub static RECORDED_CALLS: Mutex<Vec<Value>> = Mutex::new(Vec::new());

pub const PURGE_PERMISSION: &str = "products.purge";
pub const EXPORT_PERMISSION: &str = "products.export";
pub const REORDER_PERMISSION: &str = "products.reorder";

pub struct CategoryProductsTable {
    pub category: String,
}

impl TableDefinition for CategoryProductsTable {
    type Row = Product;

    const NAME: &'static str = "CategoryProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(
            db::table("products").filter(col("category").eq(self.category.clone())),
        )
        .name("category_products")
        .with_global_search(["name"])
        .column(Column::new("name"))
        .exportable(Export::new())
        .bulk_action(BulkAction::new("Delete").each(|product: Product, _| delete(product.id))))
    }

    fn signed_parameters(&self) -> Map<String, Value> {
        let mut parameters = Map::new();
        parameters.insert("category".to_owned(), Value::from(self.category.as_str()));
        parameters
    }

    async fn from_signed_parameters(
        parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        let category = parameters
            .get("category")
            .and_then(Value::as_str)
            .ok_or_else(|| laravel::abort(404))?;

        Ok(Self {
            category: category.to_owned(),
        })
    }
}

pub struct GuardedProductsTable;

impl TableDefinition for GuardedProductsTable {
    type Row = Product;

    const NAME: &'static str = "GuardedProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        let may_purge = request.header("x-permission") == Some(PURGE_PERMISSION);

        Ok(Table::for_query(db::table("products"))
            .name("guarded_products")
            .column(Column::new("name"))
            .bulk_action(
                BulkAction::new("Purge")
                    .each(|product: Product, _| delete(product.id))
                    .authorize(may_purge),
            )
            .bulk_action(
                BulkAction::new("Touch")
                    .before(|selection: BulkSelection| async move {
                        record(json!(["before", selection.ids, selection.choice]));
                        Ok(())
                    })
                    .each(|product: Product, choice| async move {
                        record(json!(["each", product.id, choice]));
                        Ok(())
                    })
                    .after(|selection: BulkSelection| async move {
                        record(json!(["after", selection.ids, selection.choice]));
                        Ok(())
                    })
                    .choices([(1, "One"), (2, "Two")]),
            ))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct SkuProductsTable;

impl TableDefinition for SkuProductsTable {
    type Row = Product;

    const NAME: &'static str = "SkuProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(db::table("products"))
            .name("sku_products")
            .row_key("sku")
            .column(Column::new("name"))
            .reorderable(Reorder::new())
            .bulk_action(BulkAction::new("Delete").each(|product: Product, _| delete(product.id))))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct ExportProductsTable;

impl TableDefinition for ExportProductsTable {
    type Row = Product;

    const NAME: &'static str = "ExportProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        let may_export = request.header("x-permission") == Some(EXPORT_PERMISSION);

        Ok(Table::for_query(db::table("products"))
            .name("export_products")
            .with_global_search(["name", "sku"])
            .filter(Filter::select(
                "category",
                [
                    ("office", "Office"),
                    ("kitchen", "Kitchen"),
                    ("garden", "Garden"),
                ],
            ))
            .filter(Filter::text("sku"))
            .column(Column::new("name").label("Name").sortable())
            .column(Column::new("sku").label("SKU"))
            .column(
                Column::new("price")
                    .label("Price")
                    .sortable()
                    .format(|price, _| Value::from(format!("EUR {price}"))),
            )
            .column(
                Column::new("stock")
                    .label("Stock")
                    .format_html(|stock, _| format!("<b>{stock}</b> &amp; counting")),
            )
            .column(
                Column::new("active")
                    .label("Active")
                    .export_as(|active, _| Value::Bool(active.as_i64() == Some(1))),
            )
            .column(Column::new("category").label("Category").export(false))
            .default_sort("name")
            .paginate(5)
            .exportable(Export::new().authorize(may_export)))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct SelectedColumnsExportTable;

impl TableDefinition for SelectedColumnsExportTable {
    type Row = Product;

    const NAME: &'static str = "SelectedColumnsExportTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(
            Table::for_query(db::table("products").filter(col("id").is_in([3, 5])))
                .column(Column::new("name").label("Name"))
                .column(Column::new("price").label("Price"))
                .column(Column::new("sku").label("SKU").export(false))
                .default_sort("id")
                .exportable(
                    Export::new()
                        .labelled_column("price", "Price (EUR)")
                        .column("sku")
                        .column("released_on")
                        .filename("selected products")
                        .decimal_separator(","),
                ),
        )
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct OfficeReorderTable;

impl TableDefinition for OfficeReorderTable {
    type Row = Product;

    const NAME: &'static str = "OfficeReorderTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(
            Table::for_query(db::table("products").filter(col("category").eq("office")))
                .name("office_products")
                .column(Column::new("name"))
                .default_sort("sort_order")
                .reorderable(Reorder::new()),
        )
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct NamedOfficeReorderTable;

impl TableDefinition for NamedOfficeReorderTable {
    type Row = Product;

    const NAME: &'static str = "NamedOfficeReorderTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(
            db::table("products")
                .filter(col("category").eq("office"))
                .order_by(col("name").asc()),
        )
        .name("named_office_products")
        .column(Column::new("name"))
        .default_sort("-id")
        .reorderable(Reorder::new()))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct GuardedReorderTable;

impl TableDefinition for GuardedReorderTable {
    type Row = Product;

    const NAME: &'static str = "GuardedReorderTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        let may_reorder = request.header("x-permission") == Some(REORDER_PERMISSION);

        Ok(Table::for_query(db::table("products"))
            .name("guarded_reorder")
            .column(Column::new("name").sortable())
            .default_sort_desc("name")
            .reorderable(Reorder::new().authorize(may_reorder)))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct UnregisteredProductsTable;

impl TableDefinition for UnregisteredProductsTable {
    type Row = Product;

    const NAME: &'static str = "UnregisteredProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(db::table("products"))
            .bulk_action(BulkAction::new("Delete").each(|product: Product, _| delete(product.id))))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct SupplierProductsTable;

impl TableDefinition for SupplierProductsTable {
    type Row = Product;

    const NAME: &'static str = "SupplierProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_model(Product::query())
            .relation("supplier", Product::supplier)
            .name("supplier_products")
            .column(Column::new("name"))
            .column(Column::new("supplier.name").sortable())
            .exportable(Export::new())
            .bulk_action(BulkAction::new("Record suppliers").each(
                |product: Product, _| async move {
                    record(json!(product.supplier.try_loaded().map(|supplier| {
                        supplier
                            .as_ref()
                            .map_or("none".to_owned(), |supplier| supplier.name.clone())
                    })));

                    Ok(())
                },
            )))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct OptionsProductsTable;

impl TableDefinition for OptionsProductsTable {
    type Row = Product;

    const NAME: &'static str = "OptionsProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        Ok(ProductsTable
            .table(request)
            .await?
            .grid()
            .layout_toggle(true)
            .grid_below(Breakpoint::Md)
            .density(Density::Compact)
            .search_placement(SearchPlacement::Above)
            .poll(30)
            .empty_state(
                EmptyState::new()
                    .title("No products")
                    .description("Add a product to get started.")
                    .filtered_title("No matching products")
                    .filtered_description("Try other filters."),
            )
            .row_class(|product: &Product| {
                if product.category == "kitchen" {
                    return RowClass::from(if product.active == 1 { "" } else { "muted" });
                }

                RowClass::list(["", "row", "0"])
                    .when("opacity-60", product.active == 0)
                    .when("font-semibold", product.stock < 3)
            })
            .column(
                Column::new("name")
                    .label("Name")
                    .sortable()
                    .url(|product: &Product| {
                        if product.stock > 0 {
                            format!("/products/{}", product.id)
                        } else {
                            String::new()
                        }
                    }),
            )
            .row_link(
                RowLink::new(|product: &Product| {
                    (product.active == 1).then(|| format!("/products/{}/switch", product.id))
                })
                .method(Method::Post),
            )
            .cell_class("py-1")
            .head_class("uppercase")
            .without_column_toggle())
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct NormalizedProductsTable;

impl TableDefinition for NormalizedProductsTable {
    type Row = Product;

    const NAME: &'static str = "NormalizedProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        Ok(ProductsTable
            .table(request)
            .await?
            .with_normalized_global_search(["name", "sku", "supplier.name"], |term: &str| {
                term.squish()
            })
            .global_search_label("Find products")
            .column(
                Column::new("name")
                    .label("Name")
                    .sortable()
                    .searchable()
                    .normalize_search(|term: &str| term.replace('-', " ")),
            ))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct MultipleProductsTable;

impl TableDefinition for MultipleProductsTable {
    type Row = Product;

    const NAME: &'static str = "MultipleProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        Ok(ProductsTable
            .table(request)
            .await?
            .filter(
                Filter::select(
                    "category",
                    [
                        ("office", "Office"),
                        ("kitchen", "Kitchen"),
                        ("garden", "Garden"),
                    ],
                )
                .multiple(true),
            )
            .filter(
                Filter::select(
                    "supplier.name",
                    [
                        ("Northwind", "Northwind"),
                        ("Contoso", "Contoso"),
                        ("Globex", "Globex"),
                    ],
                )
                .label("Supplier")
                .multiple(true),
            )
            .filter(
                Filter::select("active", [(1, "Active"), (0, "Inactive")])
                    .label("Status")
                    .multiple(true),
            )
            .filter(
                Filter::multiple_callback(
                    "skus",
                    [("CH-100", "Chair"), ("DK-200", "Desk"), ("LP-300", "Lamp")],
                    |query, _, skus| query.filter(col("sku").is_in(skus.to_vec())),
                )
                .label("SKUs"),
            ))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct ToggleProductsTable;

impl TableDefinition for ToggleProductsTable {
    type Row = Product;

    const NAME: &'static str = "ToggleProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        Ok(ProductsTable
            .table(request)
            .await?
            .filter(
                Filter::select(
                    "category",
                    [
                        ("office", "Office"),
                        ("kitchen", "Kitchen"),
                        ("garden", "Garden"),
                    ],
                )
                .multiple(true)
                .select_presets([
                    ("Indoor", vec!["office", "kitchen", "office"]),
                    ("Outdoor", vec!["garden"]),
                ])
                .pinned(true),
            )
            .filter(Filter::text("sku").label("SKU").pinned(true))
            .filter(
                Filter::toggle(
                    "stock_level",
                    [
                        ("all", "All products"),
                        ("in_stock", "In stock"),
                        ("sold_out", "Sold out"),
                    ],
                    |query, value| match value {
                        "in_stock" => query.filter(col("stock").gt(0)),
                        "sold_out" => query.filter(col("stock").eq(0)),
                        _ => query,
                    },
                )
                .label("Stock")
                .default_value("in_stock"),
            )
            .filter(Filter::toggle(
                "activity",
                [(1, "Active"), (0, "Inactive")],
                |query, value| {
                    query.filter(col("active").eq(value.parse::<i64>().unwrap_or_default()))
                },
            )))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub async fn toggle_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(ToggleProductsTable.render(&request).await?))
}

pub struct PowerProductsTable;

impl TableDefinition for PowerProductsTable {
    type Row = Product;

    const NAME: &'static str = "PowerProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        Ok(ProductsTable
            .table(request)
            .await?
            .with_global_search(["name", "sku", "supplier.name"])
            .global_search_syntax(true)
            .filter(
                Filter::select(
                    "supplier.name",
                    [
                        ("Northwind", "Northwind"),
                        ("Contoso", "Contoso"),
                        ("Globex", "Globex"),
                    ],
                )
                .label("Supplier")
                .search_key("supplier"),
            )
            .filter(
                Filter::select("active", [(1, "Active"), (0, "Inactive")])
                    .label("Status")
                    .search_key("status"),
            )
            .filter(
                Filter::select("stock", [(0, "Out of stock"), (1, "Last one")])
                    .without_no_filter_option()
                    .without_search_key(),
            )
            .filter(Filter::number("price"))
            .filter(Filter::number("units").column("stock").search_key("stock"))
            .filter(
                Filter::toggle(
                    "stock_level",
                    [
                        ("all", "All products"),
                        ("in_stock", "In stock"),
                        ("sold_out", "Sold out"),
                    ],
                    |query, value| match value {
                        "in_stock" => query.filter(col("stock").gt(0)),
                        "sold_out" => query.filter(col("stock").eq(0)),
                        _ => query,
                    },
                )
                .label("Stock level"),
            )
            .filter(Filter::callback("cheap", [("yes", "Yes")], |query, _| {
                query.filter(col("price").lt(20))
            }))
            .filter(
                Filter::callback("product", Vec::<(&str, &str)>::new(), |query, value| {
                    query.filter(col("name").eq(value))
                })
                .validate_using(|value| {
                    let is_product_number = value.strip_prefix('#').is_some_and(|digits| {
                        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
                    });

                    if is_product_number {
                        return Ok(());
                    }

                    Err(Some("Use # and a number.".to_owned()))
                })
                .apply_using(|query, value, negated| {
                    let id: i64 = value.trim_start_matches('#').parse().unwrap_or_default();

                    if negated {
                        return query.filter(col("products.id").ne(id));
                    }

                    query.filter(col("products.id").eq(id))
                }),
            ))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub async fn power_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(PowerProductsTable.render(&request).await?))
}

pub async fn multiple_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(MultipleProductsTable.render(&request).await?))
}

pub async fn normalized_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(NormalizedProductsTable.render(&request).await?))
}

pub async fn options_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(OptionsProductsTable.render(&request).await?))
}

pub async fn supplier_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(SupplierProductsTable.render(&request).await?))
}

pub async fn products_without_their_relation(request: Request) -> Json<Value> {
    let table = Table::for_model(Product::query()).column(Column::new("supplier.name"));

    match table.render(&TableRequest::from_request(&request)).await {
        Ok(props) => Json(props),
        Err(error) => Json(json!({ "error": error.to_string() })),
    }
}

pub async fn category_products(request: Request) -> laravel::Result<Json<Value>> {
    let category = request.route("category").unwrap_or_default().to_owned();

    Ok(Json(
        CategoryProductsTable { category }.render(&request).await?,
    ))
}

pub async fn export_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(ExportProductsTable.render(&request).await?))
}

pub async fn office_reorder(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(OfficeReorderTable.render(&request).await?))
}

pub async fn named_office_reorder(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(NamedOfficeReorderTable.render(&request).await?))
}

pub async fn guarded_reorder(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(GuardedReorderTable.render(&request).await?))
}

pub async fn unguarded_reorder(request: Request) -> laravel::Result<Response> {
    reorder(request).await
}

pub async fn guarded_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(GuardedProductsTable.render(&request).await?))
}

pub async fn sku_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(SkuProductsTable.render(&request).await?))
}

pub async fn unregistered_products(request: Request) -> Json<Value> {
    match UnregisteredProductsTable.render(&request).await {
        Ok(props) => Json(props),
        Err(error) => Json(json!({ "error": error.to_string() })),
    }
}

pub async fn unguarded_bulk_action(request: Request) -> laravel::Result<Response> {
    bulk_action(request).await
}

async fn delete(id: i64) -> laravel::Result<()> {
    db::table("products")
        .filter(col("id").eq(id))
        .delete()
        .await?;

    Ok(())
}

fn record(call: Value) {
    RECORDED_CALLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(call);
}

pub fn contacts() -> Vec<Value> {
    serde_json::from_str(include_str!("../fixtures/contacts.seed.json")).unwrap()
}

pub fn contacts_table() -> Table<Value> {
    Table::for_rows(contacts())
        .name("contacts")
        .with_normalized_global_search(["name", "email"], |term: &str| term.squish())
        .filter(Filter::select(
            "team",
            [("sales", "Sales"), ("support", "Support")],
        ))
        .column(Column::new("name").label("Name").sortable())
        .column(Column::new("email").label("E-mail"))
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
        .column(Column::new("calls").label("Calls").sortable())
        .column(Column::new("rate").label("Rate"))
        .row_action(
            RowAction::new("Call").url_for(|row: &Value| {
                format!("tel:{}", row["phone"].as_str().unwrap_or_default())
            }),
        )
        .total(Total::sum("calls"))
        .total(Total::average("rate"))
        .total(Total::count("name"))
        .total(Total::min("lowest_rate").column("rate"))
        .total(Total::sum("page_calls").column("calls").page_only())
        .total(Total::using_rows("names", |rows: &[Value]| {
            rows.iter()
                .filter_map(|row| row["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }))
        .totals_label("Total")
        .empty_state(
            EmptyState::new()
                .title("No contacts")
                .filtered_title("No matching contacts"),
        )
        .default_sort("name")
}

pub async fn contacts_page(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(
        contacts_table()
            .render(&TableRequest::from_request(&request))
            .await?,
    ))
}

pub struct ContactRowsTable;

impl TableDefinition for ContactRowsTable {
    type Row = Value;

    const NAME: &'static str = "ContactRowsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Value>> {
        Ok(contacts_table()
            .exportable(Export::new().filename("contacts"))
            .reorderable(Reorder::new())
            .bulk_action(
                BulkAction::new("Remember")
                    .before(|selection: BulkSelection| async move {
                        record(json!(["before", selection.ids]));
                        Ok(())
                    })
                    .each(|row: Value, _| async move {
                        record(json!(["each", row["id"]]));
                        Ok(())
                    }),
            ))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub async fn contact_rows(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(ContactRowsTable.render(&request).await?))
}

pub const FORBIDDEN_COLUMN_HEADER: &str = "x-forbidden-column";

pub struct EditProductsTable;

impl TableDefinition for EditProductsTable {
    type Row = Product;

    const NAME: &'static str = "EditProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(
            Table::for_query(db::table("products").filter(col("active").eq(1)))
                .name("edit_products")
                .column(
                    Column::new("name")
                        .format(|name, _| {
                            Value::from(name.as_str().unwrap_or_default().to_uppercase())
                        })
                        .editable(
                            Editable::text()
                                .required()
                                .rule(|value| match value.as_str() {
                                    Some(name) if name.chars().count() > 10 => Err(
                                        "The Name field must not be greater than 10 characters."
                                            .to_owned(),
                                    ),
                                    _ => Ok(()),
                                }),
                        ),
                )
                .column(Column::new("sku"))
                .column(Column::new("category").editable(Editable::select([
                    ("office", "Office"),
                    ("kitchen", "Kitchen"),
                    ("garden", "Garden"),
                ])))
                .column(
                    Column::new("stock").editable(
                        Editable::number()
                            .min(0.0)
                            .max(1000.0)
                            .can(|product: &Product| product.category != "garden"),
                    ),
                )
                .column(Column::new("active").editable(Editable::toggle()))
                .column(
                    Column::new("price").editable(Editable::number().decimals(2).save_using(
                        |product: Product, value| async move {
                            if value == json!(13) {
                                return Err(laravel::abort_with(500, "Unlucky number."));
                            }

                            record(json!(["save", product.id, value]));
                            Ok(())
                        },
                    )),
                ),
        )
    }

    async fn authorize_edit(&self, request: &Request, column: &str) -> bool {
        request.header(FORBIDDEN_COLUMN_HEADER) != Some(column)
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct UnguardedEditTable;

impl TableDefinition for UnguardedEditTable {
    type Row = Product;

    const NAME: &'static str = "UnguardedEditTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(db::table("products"))
            .name("unguarded_edit")
            .column(Column::new("name").editable(Editable::text())))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct EditableContactsTable;

impl TableDefinition for EditableContactsTable {
    type Row = Value;

    const NAME: &'static str = "EditableContactsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Value>> {
        Ok(contacts_table().column(Column::new("name").editable(Editable::text())))
    }

    async fn authorize_edit(&self, _request: &Request, _column: &str) -> bool {
        true
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub async fn edit_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(EditProductsTable.render(&request).await?))
}

pub async fn unguarded_edit(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(UnguardedEditTable.render(&request).await?))
}

pub async fn editable_contacts(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(EditableContactsTable.render(&request).await?))
}

pub struct EditableProductsTable;

impl TableDefinition for EditableProductsTable {
    type Row = Product;

    const NAME: &'static str = "EditableProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        Ok(ProductsTable
            .table(request)
            .await?
            .column(
                Column::new("name")
                    .label("Name")
                    .sortable()
                    .editable(Editable::text().placeholder("Product name")),
            )
            .column(
                Column::new("sku")
                    .label("SKU")
                    .can_be_hidden(false)
                    .editable(Editable::text()),
            )
            .column(
                Column::new("category")
                    .label("Category")
                    .editable(Editable::select([
                        ("office", "Office"),
                        ("kitchen", "Kitchen"),
                        ("garden", "Garden"),
                    ])),
            )
            .column(
                Column::new("stock")
                    .label("Stock")
                    .sortable()
                    .align(Alignment::Right)
                    .editable(
                        Editable::number()
                            .min(0.0)
                            .max(1000.0)
                            .step(1.0)
                            .can(|product: &Product| product.active == 1),
                    ),
            )
            .column(
                Column::new("active")
                    .label("Active")
                    .boolean()
                    .editable(Editable::toggle()),
            ))
    }

    async fn authorize_edit(&self, _request: &Request, column: &str) -> bool {
        column != "sku"
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub async fn editable_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(EditableProductsTable.render(&request).await?))
}
