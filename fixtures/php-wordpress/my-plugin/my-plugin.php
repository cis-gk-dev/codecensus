<?php
/*
Plugin Name: Order Badge
*/

function orderbadge_enqueue() {
    wp_enqueue_script('orderbadge', plugins_url('badge.js', __FILE__));
}
add_action('wp_enqueue_scripts', 'orderbadge_enqueue');

function orderbadge_title($title) {
    return $title . ' (orders)';
}
add_filter('the_title', 'orderbadge_title');

function orderbadge_save() {
    update_option('orderbadge_last', $_POST['last']);
}
