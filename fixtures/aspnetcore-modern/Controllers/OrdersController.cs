using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.EntityFrameworkCore;

namespace Fabrikam.Shop.Controllers;

[ApiController]
[Route("orders")]
[Authorize]
public class OrdersController : ControllerBase
{
    private readonly ShopContext _db;
    public OrdersController(ShopContext db) { _db = db; }

    [HttpGet("{id}")]
    [FabrikamCacheable(Seconds = 30)]
    public async Task<IActionResult> Get(int id)
    {
        var order = await _db.Orders.FirstOrDefaultAsync(o => o.Id == id);
        return Ok(order);
    }

    [HttpPost]
    public async Task<IActionResult> Create() { await Task.Delay(1); return Ok(); }
}
