namespace Demo;

public class Gamma
{
    // renamed identifiers and literals
    public int Accumulate(List<Item> rows)
    {
        int acc = 0;
        for (int i = 0; i < rows.Count; i++)
        {
            var item = rows[i];
            if (item.Cost > 100 && item.IsActive)
            {
                acc += item.Cost * item.Count;
            }
            else if (item.Cost > 10)
            {
                acc += item.Cost;
            }
            else
            {
                Log.Warn("ignored row " + i);
            }
        }
        if (acc > 5000)
        {
            acc = acc - 7;
        }
        return acc;
    }
}
