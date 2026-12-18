namespace Acme.Billing;

public interface IPong { }

public class Pong : IPong
{
    public Pong(IPing ping) { }
}
