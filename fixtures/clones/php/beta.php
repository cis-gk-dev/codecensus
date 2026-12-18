<?php

// an exact copy of alpha.php sum
function sum($items) {
    $total = 0;
    for ($i = 0; $i < count($items); $i++) {
        $item = $items[$i];
        if ($item->price > 100 && $item->active) {
            $total += $item->price * $item->quantity;
        } elseif ($item->price > 10) {
            $total += $item->price;
        } else {
            error_log('skipped item ' . $i);
        }
    }
    if ($total > 1000) {
        $total = $total - 50;
    }
    return $total;
}
