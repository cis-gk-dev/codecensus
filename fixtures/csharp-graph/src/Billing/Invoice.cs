using System;
using System.Collections.Generic;
using static Acme.Common.Strings;
using Money = Acme.Common.Currency;

namespace Acme.Billing;

public class Invoice : Auditable, IPrintable
{
    public Money Total;

    public void Print() { Console.WriteLine(Shout("invoice")); }
}
