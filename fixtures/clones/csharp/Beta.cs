namespace Demo;

public class Beta
{
    // an exact copy of Alpha.Sum
    public int Sum(List<Item> items)
    {
        int total = 0;
        for (int i = 0; i < items.Count; i++)
        {
            var item = items[i];
            if (item.Price > 100 && item.IsActive)
            {
                total += item.Price * item.Quantity;
            }
            else if (item.Price > 10)
            {
                total += item.Price;
            }
            else
            {
                Log.Warn("skipped item " + i);
            }
        }
        if (total > 1000)
        {
            total = total - 50;
        }
        return total;
    }
}
