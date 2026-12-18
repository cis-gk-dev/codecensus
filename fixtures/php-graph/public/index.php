<?php
require_once __DIR__ . '/../src/bootstrap.php';
include '../src/helpers.php';
require dirname(__FILE__) . '/../src/Models/User.php';

$page = $_GET['page'];
include $page . '.php';
require "pages/{$page}.php";
include 'missing/file.php';
include "../src/helpers.php";
include_once("../src/helpers.php");
require_once __DIR__ . "/../src/Models/User.php";
include '/var/www/absolute.php';
