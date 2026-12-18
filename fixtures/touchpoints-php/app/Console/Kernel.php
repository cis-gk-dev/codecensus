<?php

namespace App\Console;

class Kernel
{
    protected function schedule($schedule)
    {
        $schedule->command('ledger:export-internal')->dailyAt('02:00');
        $schedule->job(new \App\Jobs\LedgerNightly)->hourly();
    }
}
