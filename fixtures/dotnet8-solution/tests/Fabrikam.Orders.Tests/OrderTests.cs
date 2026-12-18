using Fabrikam.Orders.Core;
using Xunit;

namespace Fabrikam.Orders.Tests;

public class OrderTests
{
    [Fact]
    public void LargeOrdersAreLarge() => Assert.True(new Order(1, 2000m).IsLarge);
}
