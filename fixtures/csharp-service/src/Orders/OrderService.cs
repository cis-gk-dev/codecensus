using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;

namespace Acme.Orders;

public sealed class OrderService
{
    private readonly IOrderRepository _repository;
    private int _processed, _failed;

    public OrderService(IOrderRepository repository)
    {
        _repository = repository;
    }

    public int Processed => _processed;

    public int Failed
    {
        get { return _failed; }
        private set { _failed = value; }
    }

    public async Task<Order?> FindAsync(long id)
    {
        var order = await _repository.FindByIdAsync(id);
        return order is { Total: > 0 } ? order : null;
    }

    public async Task<IReadOnlyList<Order>> OpenOrdersAsync()
    {
        var all = await _repository.FindAllAsync();
        return all
            .Where(o => o.Status == OrderStatus.Open && o.Total > 0)
            .OrderBy(o => o.Id)
            .ToList();
    }

    public static string Describe(OrderStatus status) => status switch
    {
        OrderStatus.Open => "open",
        OrderStatus.Shipped => "shipped",
        _ => "other",
    };

    public int Price(Order order, int quantity)
    {
        var baseTotal = order.Total;
        return quantity > 10 ? baseTotal * quantity / 2 : baseTotal * quantity;
    }

    public int Reconcile(IEnumerable<Order> orders, IList<Order> ledger, bool strict)
    {
        var matched = 0;
        foreach (var order in orders)
        {
            foreach (var entry in ledger)
            {
                if (order.Id != entry.Id)
                {
                    continue;
                }
                if (strict && order.Total != entry.Total)
                {
                    _failed++;
                }
                else if (order.Status == OrderStatus.Cancelled)
                {
                    goto done;
                }
                try
                {
                    matched += Audit(order, entry);
                }
                catch (InvalidOperationException) when (strict)
                {
                    _failed++;
                }
            }
        }
    done:
        _processed += matched;
        return matched;

        int Audit(Order a, Order b)
        {
            return a.Total == b.Total ? 1 : 0;
        }
    }
}
