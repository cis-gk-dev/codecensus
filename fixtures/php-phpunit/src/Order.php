<?php
namespace Shop;

class Order
{
    public function total(array $prices): int
    {
        return array_sum($prices);
    }

    public function isLarge(int $total): bool
    {
        return $total > 100;
    }
}
