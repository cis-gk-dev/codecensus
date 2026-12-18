using Microsoft.EntityFrameworkCore;
using System.ComponentModel.DataAnnotations;

namespace Fabrikam.Shop;

public class ShopContext : DbContext
{
    public DbSet<Order> Orders => Set<Order>();
}

public class Order { [Key] public int Id { get; set; } }
