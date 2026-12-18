using System.Collections.Generic;
using System.Threading.Tasks;

namespace Acme.Orders;

public enum OrderStatus { Open, Shipped, Cancelled }

public record Order(long Id, int Total, OrderStatus Status)
{
    public bool IsEmpty => Total == 0;

    public Order WithTotal(int total) => this with { Total = total };
}

public interface IOrderRepository
{
    Task<Order?> FindByIdAsync(long id);

    Task<IReadOnlyList<Order>> FindAllAsync();
}

public struct Money
{
    public decimal Amount;
    public string Currency;

    public static Money operator +(Money a, Money b) =>
        new Money { Amount = a.Amount + b.Amount, Currency = a.Currency };
}
