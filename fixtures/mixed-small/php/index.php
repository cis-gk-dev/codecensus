<?php
// front controller
function hello($who) {
    return "hi " . $who;
}

echo hello("world");
