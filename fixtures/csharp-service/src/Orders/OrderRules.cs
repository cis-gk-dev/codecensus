namespace Acme.Orders;

public static class OrderRules
{
    public static string Classify(object value) => value switch
    {
        null => "none",
        Order { Total: > 1000 } => "large",
        Order o when o.IsEmpty => "empty",
        Order => "order",
        int n and > 0 => "positive",
        _ => "unknown",
    };

    public static int Weight(Order order)
    {
        if (order is { Status: OrderStatus.Cancelled } || order.IsEmpty)
        {
            return 0;
        }
        return order.Total switch
        {
            < 100 => 1,
            < 1000 => 2,
            _ => 3,
        };
    }
}
