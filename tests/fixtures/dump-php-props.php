<?php

use Illuminate\Database\Eloquent\Model;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;
use TranquilTools\TableBuilder\TableBuilder;

Schema::dropIfExists('products');
Schema::create('products', function ($table) {
    $table->integer('id')->primary();
    $table->string('name');
    $table->string('sku');
    $table->string('category');
    $table->float('price');
    $table->integer('stock');
    $table->integer('active');
});

$rows = json_decode(file_get_contents(getenv('SEED_FILE')), true);
DB::table('products')->insert($rows);

$product = new class extends Model {
    protected $table = 'products';

    public $timestamps = false;
};

$scenarios = json_decode(file_get_contents(getenv('SCENARIO_FILE')), true);
$output = [];

foreach ($scenarios as $name => $query) {
    $request = Request::create('http://localhost/products' . ($query === '' ? '' : '?' . $query), 'GET');
    app()->instance('request', $request);

    $table = TableBuilder::for($product->newQuery())
        ->name('products')
        ->withGlobalSearch(columns: ['name', 'sku'])
        ->selectFilter('category', ['office' => 'Office', 'kitchen' => 'Kitchen', 'garden' => 'Garden'])
        ->textFilter('sku', 'SKU')
        ->column('name', 'Name', sortable: true)
        ->column('sku', 'SKU', canBeHidden: false)
        ->column('category', 'Category')
        ->column('price', 'Price', sortable: true, alignment: 'right', as: fn ($price) => '€ ' . number_format((float) $price, 2, ',', '.'))
        ->column('stock', 'Stock', sortable: true, alignment: 'right')
        ->column('active', 'Active', boolean: true)
        ->defaultSort('name')
        ->perPageOptions([5, 10, 25])
        ->paginate(5);

    $output[$name] = json_decode(json_encode($table), true);
}

file_put_contents(getenv('OUT_FILE'), json_encode($output, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n");
echo 'written ' . count($output) . " scenarios\n";
