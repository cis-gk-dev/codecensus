<?php

use Illuminate\Support\Facades\Route;

Route::get('/orders/{id}', function ($id) {
    if (! is_numeric($id)) {
        abort(404);
    }
    return view('orders.show', ['id' => $id]);
});

Route::get('/ping', fn () => 'pong');
