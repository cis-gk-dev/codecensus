<?php

use GuzzleHttp\Client;
use Aws\Sqs\SqsClient;

// mysql_connect('commented-host', 'u', 'p'); curl_init(); must not count.
class LedgerSync
{
    public function run($dsn)
    {
        $pdo = new PDO('pgsql:host=pg-ledger.corp.example;dbname=ledger_reporting', 'reporter', 'Rep0rt3rPw');
        $other = new PDO($dsn);
        $http = new Client(['base_uri' => 'https://ledger-internal.corp.example']);
        $ch = curl_init('https://ledger-internal.corp.example/api');
        $conn = ldap_connect('ldap://dc01.corp.example');
        $ftp = ftp_connect('ftp-ledger.corp.example');
        mail('ops@corp.example', 'subject', 'body');
        file_put_contents('/var/ledger/out.csv', 'x');
        $soap = new SoapClient('http://pay-internal.corp.example/ws?wsdl');
    }
}
