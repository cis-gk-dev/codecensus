<?php
require 'vendor/autoload.php';

function render_report($rows)
{
    foreach ($rows as $row) {
        echo $row['title'] . "\n";
    }
}

render_report(array());
