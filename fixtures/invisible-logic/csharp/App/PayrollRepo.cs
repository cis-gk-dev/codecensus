using System;
using System.Data.SqlClient;
using System.Reflection;
using Dapper;
using Microsoft.EntityFrameworkCore;

namespace Acme.Payroll
{
    // Activator.CreateInstance(typeof(Commented)) and "SELECT * FROM commented_table" are comments.
    public class PayrollRepo
    {
        private dynamic cache;

        public object Load(SqlConnection conn, PayrollContext db, string kind)
        {
            var rows = conn.Query<int>("SELECT SecretColumn FROM SecretTable WHERE Id = @id");
            conn.Execute("UPDATE SecretTable SET SecretColumn = 1");
            var raw = db.Rows.FromSqlRaw("SELECT * FROM SecretTable");
            db.Database.ExecuteSqlRaw("EXEC dbo.SecretProc");
            var cmd = new SqlCommand("DELETE FROM SecretTable", conn);
            var fixedType = Type.GetType("Acme.SecretFixedType");
            var built = Type.GetType("Acme." + kind);
            var instance = Activator.CreateInstance(built);
            var method = fixedType.GetMethod("SecretMethodName");
            method.Invoke(instance, null);
            var message = "Update available";
            return instance;
        }
    }

    public static class Wiring
    {
        public static void Register(Microsoft.Extensions.DependencyInjection.IServiceCollection services)
        {
            services.AddScoped<PayrollRepo>();
            services.AddSingleton<PayrollRepo>();
        }
    }
}
