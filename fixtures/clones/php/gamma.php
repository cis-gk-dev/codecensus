<?php

// renamed identifiers and literals
function accumulate($rows) {
    $acc = 0;
    for ($i = 0; $i < count($rows); $i++) {
        $item = $rows[$i];
        if ($item->cost > 100 && $item->active) {
            $acc += $item->cost * $item->count;
        } elseif ($item->cost > 10) {
            $acc += $item->cost;
        } else {
            error_log('ignored row ' . $i);
        }
    }
    if ($acc > 5000) {
        $acc = $acc - 7;
    }
    return $acc;
}
