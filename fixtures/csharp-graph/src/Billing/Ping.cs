namespace Acme.Billing;

public interface IPing { }

public class Ping : IPing
{
    public Ping(IPong pong) { }
}
