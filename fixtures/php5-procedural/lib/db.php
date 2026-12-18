<?php
function clean($s) {
    if (get_magic_quotes_gpc()) {
        $s = stripslashes($s);
    }
    return mysql_real_escape_string($s);
}

function valid_zip($zip) {
    return ereg('^[0-9]{5}$', $zip);
}

function parts($line) {
    return split(',', $line);
}

function first_pair($list) {
    return each($list);
}

function make_filter() {
    return create_function('$a', 'return $a > 1;');
}

function seal($data) {
    return mcrypt_encrypt(MCRYPT_RIJNDAEL_128, 'k', $data, MCRYPT_MODE_CBC);
}

function remember($key) {
    $_SESSION['last'] = $key;
    return isset($_COOKIE['seen']) ? $_SERVER['REMOTE_ADDR'] : $GLOBALS['default'];
}

function run($code) {
    eval($code);
}
