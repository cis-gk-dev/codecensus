<?php

namespace App\Enums;

enum OrderStatus: string
{
    case Open = 'open';
    case Shipped = 'shipped';
    case Cancelled = 'cancelled';

    const INITIAL = self::Open;

    public function label(): string
    {
        return match ($this) {
            self::Open => 'Open',
            self::Shipped => 'Shipped',
            self::Cancelled => 'Cancelled',
        };
    }

    public function isFinal(): bool
    {
        return $this === self::Shipped || $this === self::Cancelled;
    }

    public static function fromLabel(string $label): self
    {
        foreach (self::cases() as $case) {
            if ($case->label() === $label) {
                return $case;
            }
        }
        throw new \ValueError($label);
    }
}
