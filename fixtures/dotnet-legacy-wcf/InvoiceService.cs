using System.ServiceModel;

namespace Contoso.Billing
{
    [ServiceContract]
    public interface IInvoiceService
    {
        [OperationContract] decimal Total(int id);
    }

    [BillingAudited]
    public class InvoiceService : IInvoiceService
    {
        public decimal Total(int id) { return 0; }
    }
}
