using System.IO;
using System.Net.Http;
using System.Net.Mail;
using System.Data.SqlClient;
using System.ServiceModel;
using System.Messaging;
using Hangfire;
using Azure.Messaging.ServiceBus;

namespace Corp.Example.Ledger
{
    public class LedgerService
    {
        // Server=commented-host;Database=CommentedDb;User Id=x;Password=y; must not count.
        private readonly HttpClient _http = new HttpClient();

        public void Run()
        {
            var conn = new SqlConnection("Server=sql-ledger.corp.example;Database=LedgerDb;User Id=sa_ledger;Password=SqlPassw0rd;");
            File.WriteAllText(@"C:\ledger\out\ledger.txt", "x");
            var queue = new MessageQueue(@".\Private$\ledger-internal-queue");
            new SmtpClient("smtp.corp.example").Send("a@corp.example", "b@corp.example", "s", "b");
            RecurringJob.AddOrUpdate("ledger-nightly", () => Run(), Cron.Daily);
        }
    }
}
