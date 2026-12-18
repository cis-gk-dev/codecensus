package shop;

public class Settings {
    // Fake credentials for the codecensus secrets fixture. None is real.
    private static final String DB_PASSWORD = "Tr0ub4dor&3xyz";
    private static final String CONNECTION = "Server=db01;Database=shop;User Id=sa;Password=Pr0dPassw0rd;";
    private static final String BUCKET_KEY_ID = "AKIAQ7ZLEAKCANARY2XY";
    private static final String SERVICE_JWT = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJmYWtlLXVzZXIifQ.c2lnbmF0dXJlLXBsYWNlaG9sZGVy";

    public String password() {
        return DB_PASSWORD;
    }
}
