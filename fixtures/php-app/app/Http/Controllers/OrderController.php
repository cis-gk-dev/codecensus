<?php

declare(strict_types=1);

namespace App\Http\Controllers;

use App\Enums\OrderStatus;
use App\Models\Concerns\HasAudit;

final class OrderController extends Controller
{
    use HasAudit;

    private const PAGE_SIZE = 25;

    private array $pending = [];

    public function __construct(
        private readonly OrderRepository $orders,
        protected ?Logger $logger = null,
    ) {
    }

    public function index(Request $request): Response
    {
        $status = $request->query('status') ?? 'open';
        $orders = $this->orders->forStatus($status);

        if ($orders->isEmpty() && $request->wantsJson()) {
            return response()->json([]);
        }

        return view('orders.index', [
            'orders' => $orders->map(fn (Order $o) => $o->total > 100 ? $o->withTax() : $o),
        ]);
    }

    public function update(Request $request, Order $order): Response
    {
        try {
            $next = match ($request->input('action')) {
                'ship' => OrderStatus::Shipped,
                'cancel', 'void' => OrderStatus::Cancelled,
                default => throw new \InvalidArgumentException('bad action'),
            };
            $this->audit($order, $next);
        } catch (\InvalidArgumentException | \DomainException $e) {
            $this->logger?->warning($e->getMessage());
            return response('invalid', 422);
        } finally {
            $this->flush();
        }

        return response('ok');
    }

    private function flush(): void
    {
        foreach ($this->pending as $id => $callback) {
            if ($callback instanceof \Closure) {
                $callback($id);
            } else {
                unset($this->pending[$id]);
            }
        }
    }

    public function depth(Category $category): int
    {
        return $category->parent === null ? 0 : 1 + $this->depth($category->parent);
    }
}
