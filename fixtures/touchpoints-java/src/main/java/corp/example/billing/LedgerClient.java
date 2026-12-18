package corp.example.billing;

import java.io.File;
import java.nio.file.Files;
import javax.jms.ConnectionFactory;
import javax.xml.ws.WebServiceRef;
import org.quartz.Job;
import org.springframework.scheduling.annotation.Scheduled;
import org.springframework.web.client.RestTemplate;
import org.springframework.web.reactive.function.client.WebClient;
import com.rabbitmq.client.Channel;
import com.amazonaws.services.sqs.AmazonSQS;

public class LedgerClient {
    // jdbc:oracle:thin:@commented-out-host:1521/COMMENTEDDB must not count.
    private static final String ORACLE = "jdbc:oracle:thin:@ora-ledger.corp.example:1521/LEDGERDB";
    private final RestTemplate rest = new RestTemplate();
    private final WebClient web = WebClient.create("https://ledger-internal.corp.example");

    @Scheduled(cron = "0 0 2 * * *")
    public void nightly() throws Exception {
        File export = new File("/var/ledger/export/ledger.csv");
        Files.readAllLines(export.toPath());
        Class.forName("org.postgresql.Driver");
    }
}
