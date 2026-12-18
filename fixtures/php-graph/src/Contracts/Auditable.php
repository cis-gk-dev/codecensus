<?php
namespace App\Contracts;

interface Auditable
{
    public function audit(): string;
}
