using System.Collections.Generic;

namespace Shop
{
    public class Orders
    {
        public int Total(IEnumerable<int> prices)
        {
            var sum = 0;
            foreach (var price in prices)
            {
                sum += price;
            }
            return sum;
        }

        public bool IsLarge(int total) => total > 100;
    }
}
