<?php

namespace App\Models\Concerns;

trait HasAudit
{
    protected array $trail = [];

    public function audit(object $subject, mixed $change): void
    {
        $this->trail[] = [get_class($subject), $change];
        if (count($this->trail) > 100) {
            array_shift($this->trail);
        }
    }

    public function trail(): array
    {
        return $this->trail;
    }
}
