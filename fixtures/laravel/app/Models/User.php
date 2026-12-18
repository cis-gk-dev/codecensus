<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Model;

class User extends Model
{
    protected $fillable = ['name', 'email'];

    public function displayName(): string
    {
        return strtoupper($this->name);
    }
}
