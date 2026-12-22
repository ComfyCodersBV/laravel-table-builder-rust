<?php

declare(strict_types=1);

use Carbon\Carbon;
use Carbon\CarbonImmutable;
use Illuminate\Database\Eloquent\Builder;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;
use Illuminate\Foundation\Http\Middleware\ConvertEmptyStringsToNull;
use Illuminate\Foundation\Http\Middleware\TrimStrings;
use Illuminate\Http\Request;
use Illuminate\Support\Collection;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\HtmlString;
use Illuminate\Support\Str;
use Kirschbaum\PowerJoins\PowerJoinsServiceProvider;
use Orchestra\Testbench\Foundation\Application;
use TranquilTools\TableBuilder\AbstractTable;
use TranquilTools\TableBuilder\Components\DateRangePreset;
use TranquilTools\TableBuilder\Components\Editable;
use TranquilTools\TableBuilder\TableBuilder;
use TranquilTools\TableBuilder\TableBuilderServiceProvider;

function throughGlobalMiddleware(Request $request): Request
{
    $passThrough = fn (Request $request): Request => $request;

    $request = (new TrimStrings)->handle($request, $passThrough);

    return (new ConvertEmptyStringsToNull)->handle($request, $passThrough);
}

require getcwd() . '/vendor/autoload.php';

$fixtures = __DIR__;
$outputFile = $argv[1] ?? "{$fixtures}/php-props.json";
$exportFile = $argv[2] ?? dirname($outputFile) . '/php-export.csv';
$exportQuery = 'products_filter[active]=1&products_sort=-price';

$app = Application::create(
    options: [
        'extra' => [
            'providers' => [
                PowerJoinsServiceProvider::class,
                TableBuilderServiceProvider::class,
            ],
            'dont-discover' => [
                '*',
            ],
        ],
    ],
);

$app['config']->set('app.url', 'http://localhost');
$app['config']->set('app.key', 'base64:2fl+Ktvkfl+Fuz4Qp/A75G2RTiWVA/ZoKZvp6fiiM10=');
$app['config']->set('database.default', 'fixture');
$app['config']->set('database.connections.fixture', [
    'driver' => 'sqlite',
    'database' => ':memory:',
    'prefix' => '',
    'foreign_key_constraints' => true,
]);

Schema::create('suppliers', function ($table) {
    $table->integer('id')->primary();
    $table->string('name');
});

Schema::create('products', function ($table) {
    $table->integer('id')->primary();
    $table->string('name');
    $table->string('sku');
    $table->string('category');
    $table->float('price');
    $table->integer('stock');
    $table->integer('active');
    $table->date('released_on')->nullable();
    $table->dateTime('starts_at')->nullable();
    $table->dateTime('ends_at')->nullable();
    $table->date('ends_on')->nullable();
    $table->integer('sort_order')->default(0);
    $table->integer('supplier_id')->nullable();
});

DB::table('suppliers')->insert(json_decode(file_get_contents("{$fixtures}/suppliers.seed.json"), true));
DB::table('products')->insert(json_decode(file_get_contents("{$fixtures}/products.seed.json"), true));

$now = CarbonImmutable::parse('2026-10-18 23:30:00', 'UTC');
Carbon::setTestNow($now);
CarbonImmutable::setTestNow($now);

final class Supplier extends Model
{
    public $timestamps = false;
}

final class Product extends Model
{
    public $timestamps = false;

    public function supplier(): BelongsTo
    {
        return $this->belongsTo(Supplier::class);
    }
}

class ProductsTable extends AbstractTable
{
    public function for()
    {
        return Product::query();
    }

    public function configure(TableBuilder $table): void
    {
        $table
            ->name('products')
            ->withGlobalSearch(columns: ['name', 'sku', 'supplier.name'])
            ->selectFilter('category', ['office' => 'Office', 'kitchen' => 'Kitchen', 'garden' => 'Garden'])
            ->textFilter('sku', 'SKU')
            ->selectFilter('supplier.name', ['Northwind' => 'Northwind', 'Contoso' => 'Contoso', 'Globex' => 'Globex'], 'Supplier')
            ->selectFilter('active', [1 => 'Active', 0 => 'Inactive'], 'Status')
            ->selectFilter('stock', [0 => 'Out of stock', 1 => 'Last one'], noFilterOption: false)
            ->dateFilter('released_on')
            ->dateRangeFilter('released', column: 'released_on', defaultFrom: '2000-01-01', presets: ['this_month'])
            ->dateFilter('starts_on', column: 'starts_at', timezone: 'Europe/Amsterdam')
            ->dateRangeFilter('starts', column: 'starts_at', timezone: 'Europe/Amsterdam', presets: ['today', 'this_week', 'next_week'])
            ->dateRangeFilter('scheduled', column: 'starts_at', presets: ['today', 'upcoming', 'past', 'this_month'])
            ->dateRangeFilter('period', column: 'starts_at', endColumn: 'ends_at', presets: [
                'today',
                'upcoming',
                'past',
                'this_week',
                'last_week',
                'next_week',
                'this_month',
                'last_month',
                'next_month',
                'this_year',
                'past' => 'Before now',
                'fortnight' => DateRangePreset::make('fortnight', 'Next two weeks', fn (CarbonImmutable $now) => [$now->startOfDay(), $now->startOfDay()->addWeeks(2)]),
                'last_ten_days' => fn (CarbonImmutable $now) => [$now->subDays(10), $now],
            ])
            ->dateRangeFilter('sunday_period', column: 'starts_at', endColumn: 'ends_at', presets: ['this_week', 'last_week', 'next_week'])
            ->dateFilter('released_in_new_york_on', column: 'released_on', timezone: 'America/New_York', dateOnly: true)
            ->dateRangeFilter('release_window', column: 'released_on', presets: [
                'upcoming',
                'past',
                'next_36_hours' => fn (CarbonImmutable $now) => [$now->addHours(3), $now->addHours(36)],
            ], dateOnly: true)
            ->dateRangeFilter('released_in_new_york', column: 'released_on', timezone: 'America/New_York', dateOnly: true)
            ->dateRangeFilter('release_run', column: 'released_on', endColumn: 'ends_on', presets: ['upcoming', 'past'], dateOnly: true)
            ->layoutToggle()
            ->density('compact')
            ->rowClass(fn (Product $row) => ['opacity-60' => $row->active === 0, 'text-red-600' => $row->stock === 0])
            ->selectionPreset('Select sold out', fn (Product $row) => $row->stock === 0, icon: 'list-checks')
            ->rowActionsIconOnly()
            ->rowAction('Edit', url: fn (object $row) => "/products/{$row->id}/edit", iconOnly: false)
            ->rowAction(
                'Delete',
                url: fn (object $row) => "/products/{$row->id}",
                method: 'DELETE',
                confirm: fn (object $row) => "Delete {$row->name}?",
                variant: 'destructive',
                visible: fn (object $row) => $row->active === 1,
                disabled: fn (object $row) => $row->stock > 10 ? 'Still in stock' : false,
            )
            ->rowAction(
                'Archive',
                url: '/products/archive',
                method: 'post',
                confirm: 'Archive this product?',
                variant: 'secondary',
                disabled: fn (object $row) => $row->category === 'garden',
                icon: fn (object $row) => $row->category === 'office' ? 'archive' : null,
            )
            ->rowAction(
                'Export',
                url: fn (object $row) => $row->category === 'garden' ? null : "/products/{$row->id}/export",
                key: 'download',
                download: 'product.csv',
                icon: 'download',
            )
            ->rowAction(
                'Datasheet',
                url: fn (object $row) => "/products/{$row->id}/datasheet",
                confirm: fn (object $row) => $row->stock === 0 ? 'Out of stock, open anyway?' : '',
                download: true,
            )
            ->rowAction('Remove', url: '/products/remove', method: 'delete', visible: fn (object $row) => $row->stock === 0)
            ->rowAction('Pause', url: '/products/pause', disabled: 'Paused for stocktaking', variant: 'ghost')
            ->rowAction('Preview', url: fn (object $row) => "/products/{$row->id}/preview", icon: 'external-link', newTab: true)
            ->rowAction('Restock', url: fn (object $row) => "/products?restock={$row->id}", replace: true, preserveState: true, preserveScroll: true, only: ['products'])
            ->column('name', 'Name', sortable: true)
            ->column('sku', 'SKU', canBeHidden: false)
            ->column('category', 'Category', url: fn (Product $row) => "/products?products_filter[category]={$row->category}")
            ->column('supplier.name', 'Supplier', sortable: true, as: fn (?string $name) => $name ?? 'No supplier')
            ->column('price', 'Price', sortable: true, alignment: 'right', as: fn ($price) => '€ ' . number_format((float) $price, 2, ',', '.'), exportAs: fn ($price) => (float) $price)
            ->column('stock', 'Stock', sortable: true, alignment: 'right')
            ->column('active', 'Active', boolean: true)
            ->column('released_on', 'Released')
            ->column('starts_at', 'Starts')
            ->column('ends_at', 'Ends', export: false)
            ->total('price', format: fn ($price) => '€ ' . number_format((float) $price, 2, ',', '.'))
            ->total('stock')
            ->total('name', 'count', format: fn (int $count) => new HtmlString("<em>{$count} products</em>"))
            ->total('average_stock', 'avg', column: 'stock')
            ->total('cheapest', 'min', column: 'price')
            ->total('most_stock', 'max', column: 'stock')
            ->total('sku', 'max', format: fn (?string $sku) => "<b>{$sku}</b>")
            ->total('released_on', 'max')
            ->total('active', fn (Builder $query) => $query->where('active', 1)->count())
            ->total('page_stock', column: 'stock', pageOnly: true)
            ->total('page_price', column: 'price', pageOnly: true)
            ->total('page_average_stock', 'avg', column: 'stock', pageOnly: true)
            ->total('page_cheapest', 'min', column: 'price', pageOnly: true)
            ->total('skus', fn (Collection $rows) => $rows->pluck('sku')->implode(', '), pageOnly: true)
            ->totalsLabel('Total')
            ->defaultSort('name')
            ->perPageOptions([5, 10, 25])
            ->paginate(5)
            ->bulkAction(
                'Delete selected',
                each: fn (object $row) => DB::table('products')->where('id', $row->id)->delete(),
                confirm: true,
                confirmText: 'This cannot be undone.',
                confirmButton: 'Delete',
                cancelButton: 'Keep',
                requirePassword: 'current_password',
            )
            ->bulkAction(
                'Move to category',
                each: fn (object $row, string $choice) => DB::table('products')->where('id', $row->id)->update(['category' => $choice]),
                confirm: 'Move the selected products?',
                choices: ['office' => 'Office', 'kitchen' => 'Kitchen', 'garden' => 'Garden'],
                choicesLabel: 'Category',
            )
            ->bulkAction(
                'Deactivate',
                each: fn (object $row) => DB::table('products')->where('id', $row->id)->update(['active' => 0]),
                requirePassword: true,
                button: true,
                icon: 'archive',
            )
            ->bulkActionsAlwaysVisible()
            ->selectionNoun('product', 'products')
            ->exportable()
            ->reorderable();
    }
}

final class OptionsProductsTable extends ProductsTable
{
    public function configure(TableBuilder $table): void
    {
        parent::configure($table);

        $table
            ->grid()
            ->layoutToggle()
            ->gridBelow('md')
            ->density('compact')
            ->searchPlacement('above')
            ->poll(30)
            ->emptyState(
                title: 'No products',
                description: 'Add a product to get started.',
                filteredTitle: 'No matching products',
                filteredDescription: 'Try other filters.',
            )
            ->rowClass(fn (Product $row) => $row->category === 'kitchen'
                ? ($row->active === 1 ? '' : 'muted')
                : ['', 'row', '0', 'opacity-60' => $row->active === 0, 'font-semibold' => $row->stock < 3])
            ->column('name', 'Name', sortable: true, url: fn (Product $row) => $row->stock > 0 ? "/products/{$row->id}" : '')
            ->rowLink(fn (Product $row) => $row->active === 1 ? "/products/{$row->id}/switch" : null, method: 'post')
            ->class('py-1', 'uppercase')
            ->withoutColumnToggle();
    }
}

final class NormalizedProductsTable extends ProductsTable
{
    public function configure(TableBuilder $table): void
    {
        parent::configure($table);

        $table
            ->withGlobalSearch(
                label: 'Find products',
                columns: ['name', 'sku', 'supplier.name'],
                normalize: fn (string $term): string => Str::squish($term),
            )
            ->column(
                'name',
                'Name',
                sortable: true,
                searchable: true,
                normalizeSearch: fn (string $term): string => str_replace('-', ' ', $term),
            );
    }
}

final class MultipleProductsTable extends ProductsTable
{
    public function configure(TableBuilder $table): void
    {
        parent::configure($table);

        $table
            ->selectFilter('category', ['office' => 'Office', 'kitchen' => 'Kitchen', 'garden' => 'Garden'], multiple: true)
            ->selectFilter('supplier.name', ['Northwind' => 'Northwind', 'Contoso' => 'Contoso', 'Globex' => 'Globex'], 'Supplier', multiple: true)
            ->selectFilter('active', [1 => 'Active', 0 => 'Inactive'], 'Status', multiple: true)
            ->callbackFilter(
                'skus',
                ['CH-100' => 'Chair', 'DK-200' => 'Desk', 'LP-300' => 'Lamp'],
                fn (Builder $query, string $value, array $skus) => $query->whereIn('sku', $skus),
                'SKUs',
                multiple: true,
            );
    }
}

final class ToggleProductsTable extends ProductsTable
{
    public function configure(TableBuilder $table): void
    {
        parent::configure($table);

        $table
            ->selectFilter(
                'category',
                ['office' => 'Office', 'kitchen' => 'Kitchen', 'garden' => 'Garden'],
                multiple: true,
                presets: ['Indoor' => ['office', 'kitchen', 'office'], 'Outdoor' => ['garden']],
                pinned: true,
            )
            ->textFilter('sku', 'SKU', pinned: true)
            ->toggleFilter(
                'stock_level',
                ['all' => 'All products', 'in_stock' => 'In stock', 'sold_out' => 'Sold out'],
                fn (Builder $query, string $value) => match ($value) {
                    'in_stock' => $query->where('stock', '>', 0),
                    'sold_out' => $query->where('stock', 0),
                    default => $query,
                },
                'Stock',
                defaultValue: 'in_stock',
            )
            ->toggleFilter(
                'activity',
                [1 => 'Active', 0 => 'Inactive'],
                fn (Builder $query, string $value) => $query->where('active', (int) $value),
            );
    }
}

final class EditableProductsTable extends ProductsTable
{
    public function authorizeEdit(Request $request, string $column): bool
    {
        return $column !== 'sku';
    }

    public function configure(TableBuilder $table): void
    {
        parent::configure($table);

        $table
            ->column('name', 'Name', sortable: true, editable: Editable::text()->placeholder('Product name'))
            ->column('sku', 'SKU', canBeHidden: false, editable: Editable::text())
            ->column('category', 'Category', editable: Editable::select(['office' => 'Office', 'kitchen' => 'Kitchen', 'garden' => 'Garden']))
            ->column('stock', 'Stock', sortable: true, alignment: 'right', editable: Editable::number(min: 0, max: 1000, step: 1)->can(fn (Product $row) => $row->active === 1))
            ->column('active', 'Active', boolean: true, editable: Editable::toggle());
    }
}

final class PowerProductsTable extends ProductsTable
{
    public function configure(TableBuilder $table): void
    {
        parent::configure($table);

        $table
            ->withGlobalSearch(columns: ['name', 'sku', 'supplier.name'], syntax: true)
            ->selectFilter('supplier.name', ['Northwind' => 'Northwind', 'Contoso' => 'Contoso', 'Globex' => 'Globex'], 'Supplier', searchKey: 'supplier')
            ->selectFilter('active', [1 => 'Active', 0 => 'Inactive'], 'Status', searchKey: 'status')
            ->selectFilter('stock', [0 => 'Out of stock', 1 => 'Last one'], noFilterOption: false, searchKey: false)
            ->numberFilter('price')
            ->numberFilter('units', column: 'stock', searchKey: 'stock')
            ->toggleFilter(
                'stock_level',
                ['all' => 'All products', 'in_stock' => 'In stock', 'sold_out' => 'Sold out'],
                fn (Builder $query, string $value) => match ($value) {
                    'in_stock' => $query->where('stock', '>', 0),
                    'sold_out' => $query->where('stock', 0),
                    default => $query,
                },
                'Stock level',
            )
            ->callbackFilter(
                'cheap',
                ['yes' => 'Yes'],
                fn (Builder $query) => $query->where('price', '<', 20),
            )
            ->callbackFilter(
                'product',
                [],
                fn (Builder $query, string $value) => $query->where('name', $value),
                validateUsing: fn (string $value) => preg_match('/^#\d+$/', $value) === 1 ? true : 'Use # and a number.',
                applyUsing: fn (Builder $query, string $value, bool $negated) => $query->where('products.id', $negated ? '!=' : '=', (int) substr($value, 1)),
            );
    }
}

final class ContactsTable extends AbstractTable
{
    public function for()
    {
        return collect(json_decode(file_get_contents(__DIR__ . '/contacts.seed.json'), true));
    }

    public function configure(TableBuilder $table): void
    {
        $table
            ->name('contacts')
            ->withGlobalSearch(
                columns: ['name', 'email'],
                normalize: fn (string $term): string => Str::squish($term),
            )
            ->selectFilter('team', ['sales' => 'Sales', 'support' => 'Support'])
            ->column('name', 'Name', sortable: true)
            ->column('email', 'E-mail')
            ->column(
                'phone',
                'Phone',
                searchable: true,
                normalizeSearch: fn (string $term): string => preg_replace('/[^0-9+]/', '', $term) ?? '',
            )
            ->column('calls', 'Calls', sortable: true)
            ->column('rate', 'Rate')
            ->rowAction('Call', url: fn (array $row) => "tel:{$row['phone']}")
            ->total('calls')
            ->total('rate', 'avg')
            ->total('name', 'count')
            ->total('lowest_rate', 'min', column: 'rate')
            ->total('page_calls', column: 'calls', pageOnly: true)
            ->total('names', fn (Collection $rows) => $rows->pluck('name')->implode(', '))
            ->totalsLabel('Total')
            ->emptyState(title: 'No contacts', filteredTitle: 'No matching contacts')
            ->defaultSort('name');
    }
}

TableBuilder::defaultRowActionIcons();

$scenarios = json_decode(file_get_contents("{$fixtures}/scenarios.json"), true);
$output = [];

foreach ($scenarios as $name => $query) {
    $locale = str_starts_with($name, 'sunday_week_') ? 'en_US' : 'en';
    Carbon::setLocale($locale);
    CarbonImmutable::setLocale($locale);

    [$path, $table] = match (true) {
        str_starts_with($name, 'options_') => ['/products-with-options', OptionsProductsTable::class],
        str_starts_with($name, 'contacts_') => ['/contacts', ContactsTable::class],
        str_starts_with($name, 'normalized_') => ['/normalized-products', NormalizedProductsTable::class],
        str_starts_with($name, 'multiple_') => ['/multiple-products', MultipleProductsTable::class],
        str_starts_with($name, 'toggle_') => ['/toggle-products', ToggleProductsTable::class],
        str_starts_with($name, 'editable_') => ['/editable-products', EditableProductsTable::class],
        str_starts_with($name, 'power_') => ['/power-products', PowerProductsTable::class],
        default => ['/products', ProductsTable::class],
    };
    $request = throughGlobalMiddleware(Request::create("http://localhost{$path}" . ($query === '' ? '' : '?' . $query), 'GET'));
    $app->instance('request', $request);

    $output[$name] = json_decode(json_encode($table::build()), true);
}

Carbon::setLocale('en');
CarbonImmutable::setLocale('en');

$exportRequest = throughGlobalMiddleware(Request::create("http://localhost/table/export?{$exportQuery}", 'GET'));
$app->instance('request', $exportRequest);

ob_start();
(new ProductsTable())->export($exportRequest)->sendContent();
file_put_contents($exportFile, ob_get_clean());

fwrite(STDOUT, sprintf("Wrote the export of %s to %s\n", $exportQuery, $exportFile));

file_put_contents($outputFile, json_encode($output, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n");

fwrite(STDOUT, sprintf("Wrote %d scenarios to %s\n", count($output), $outputFile));
