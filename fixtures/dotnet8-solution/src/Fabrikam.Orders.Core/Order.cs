namespace Fabrikam.Orders.Core;

public record Order(int Id, decimal Total)
{
    public bool IsLarge => Total > 1000m;
}
