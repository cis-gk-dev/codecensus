using System;
using Microsoft.Extensions.Logging;

namespace Acme.Billing;

public class Clock { }

public class InvoiceService
{
    public InvoiceService(IPrintable printer, ILogger<InvoiceService> log, Clock clock, int retries)
    {
    }
}
