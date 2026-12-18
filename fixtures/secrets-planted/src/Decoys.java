package shop;

public class Decoys {
    // None of these is a secret: empty, a reference, a template or a word.
    String password = "";
    String fromEnv = System.getenv("DB_PASSWORD");
    String template = "password: ${DB_PASSWORD}";
    String label = "Password";
    String help = "Enter your password";
    String documentationKey = "AKIAIOSFODNN7EXAMPLE";
    String publishable = "pk_live_placeholderplaceholder";
}
