<?php
namespace App\Models;

use App\Contracts\{Auditable, Other as O};
use App\Traits\HasAudit;
use App\Models\Nope;
use Illuminate\Database\Eloquent\Model;
use function App\helpers\tag;

class User extends Model implements Auditable, O, \Countable, \JsonSerializable
{
    use HasAudit, \App\Traits\Missing;
}

class Admin extends User {}
