<?php
// Legacy data access, PHP 5 style.
$GLOBALS['db'] = null;

function db_connect($host, $user, $pass) {
    $link = mysql_connect($host, $user, $pass);
    if (!$link) {
        die('no connection');
    }
    return $link;
}

function db_fetch_all($sql) {
    $rows = array();
    $result = mysql_query($sql);
    while ($row = mysql_fetch_assoc($result)) {
        if (isset($row['id']) && $row['id'] > 0 || $row['legacy']) {
            $rows[] = $row;
        } elseif ($row['skip']) {
            continue;
        } else {
            $rows[] = array();
        }
    }
    return $rows;
}
