<?php

declare(strict_types=1);

use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;
use Orchestra\Testbench\Foundation\Application;
use TranquilTools\TableBuilder\TableBuilder;
use TranquilTools\TableBuilder\TableBuilderServiceProvider;

require getcwd() . '/vendor/autoload.php';

$fixtures = __DIR__;
$outputFile = $argv[1] ?? "{$fixtures}/php-props.json";

$app = Application::create(
    options: [
        'extra' => [
            'providers' => [
                TableBuilderServiceProvider::class,
            ],
            'dont-discover' => [
                '*',
            ],
        ],
    ],
);

$app['config']->set('app.url', 'http://localhost');
$app['config']->set('database.default', 'fixture');
$app['config']->set('database.connections.fixture', [
    'driver' => 'sqlite',
    'database' => ':memory:',
    'prefix' => '',
    'foreign_key_constraints' => true,
]);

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
});

DB::table('products')->insert(json_decode(file_get_contents("{$fixtures}/products.seed.json"), true));

$scenarios = json_decode(file_get_contents("{$fixtures}/scenarios.json"), true);
$output = [];

foreach ($scenarios as $name => $query) {
    $request = Request::create('http://localhost/products' . ($query === '' ? '' : '?' . $query), 'GET');
    $app->instance('request', $request);

    $table = TableBuilder::for(DB::table('products'))
        ->name('products')
        ->withGlobalSearch(columns: ['name', 'sku'])
        ->selectFilter('category', ['office' => 'Office', 'kitchen' => 'Kitchen', 'garden' => 'Garden'])
        ->textFilter('sku', 'SKU')
        ->selectFilter('active', [1 => 'Active', 0 => 'Inactive'], 'Status')
        ->selectFilter('stock', [0 => 'Out of stock', 1 => 'Last one'], noFilterOption: false)
        ->column('name', 'Name', sortable: true)
        ->column('sku', 'SKU', canBeHidden: false)
        ->column('category', 'Category')
        ->column('price', 'Price', sortable: true, alignment: 'right', as: fn ($price) => '€ ' . number_format((float) $price, 2, ',', '.'))
        ->column('stock', 'Stock', sortable: true, alignment: 'right')
        ->column('active', 'Active', boolean: true)
        ->column('released_on', 'Released')
        ->column('starts_at', 'Starts')
        ->column('ends_at', 'Ends')
        ->defaultSort('name')
        ->perPageOptions([5, 10, 25])
        ->paginate(5);

    $output[$name] = json_decode(json_encode($table), true);
}

file_put_contents($outputFile, json_encode($output, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n");

fwrite(STDOUT, sprintf("Wrote %d scenarios to %s\n", count($output), $outputFile));
