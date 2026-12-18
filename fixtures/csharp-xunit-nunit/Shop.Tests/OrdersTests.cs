using System;
using Moq;
using Shop;
using Xunit;

namespace Shop.Tests
{
    public class OrdersTests
    {
        [Fact]
        public void SumsPrices()
        {
            Assert.Equal(6, new Orders().Total(new[] { 1, 2, 3 }));
        }

        [Theory]
        [InlineData(101)]
        [InlineData(500)]
        public void LargeOrders(int total)
        {
            Assert.True(new Orders().IsLarge(total));
        }

        [Fact]
        public void RejectsNull()
        {
            Assert.Throws<ArgumentNullException>(() => new Orders().Total(null));
        }

        [Fact]
        public void UsesAMock()
        {
            var mock = new Mock<IDisposable>();
            Assert.NotNull(mock.Object);
        }
    }
}
