import java.util.List;
import java.util.Optional;
import java.util.stream.Collectors;

public class Api {
    void use() {
        List<String> names = List.of("a", "b");
        Optional<String> first = Optional.empty();
        boolean empty = first.isEmpty();
        String text = " x ".strip();
        java.net.http.HttpClient client = null;
        javax.xml.bind.JAXBContext context = null;
        String joined = names.stream().collect(Collectors.joining(","));
        java.util.concurrent.Flow.Subscriber<String> subscriber = null;
    }
}
