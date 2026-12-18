<?php
class Mailer {
    var $from;
    var $queue = array();

    function Mailer($from) {
        $this->from = $from;
    }

    function send($to, $subject, $body) {
        if (!mail($to, $subject, $body)) {
            return false;
        }
        $this->queue[] = $to;
        return true;
    }

    function flush_all() {
        foreach ($this->queue as $to) {
            if ($to == '' or $to == null) {
                continue;
            }
            $this->send($to, 'hi', 'body');
        }
    }
}
