<?php

return [
    'default' => env('DB_CONNECTION', 'mysql'),
    'connections' => [
        'mysql' => [
            'driver' => 'mysql',
            'host' => 'db-prod-01.corp.example',
            'database' => 'billing_ledger',
            'username' => 'svc_billing',
            'password' => 'S3cretPassw0rd!',
        ],
        'legacy' => [
            'driver' => 'sqlsrv',
            'dsn' => 'sqlsrv:Server=sql-ledger.corp.example;Database=LedgerDb',
        ],
    ],
    'redis' => ['client' => 'predis', 'default' => ['host' => 'redis-ledger.corp.example']],
];
