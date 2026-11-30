import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.function.Function;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class Main {
    static Optional<String> find(Object k) {
        return k.toString().isEmpty() ? Optional.empty() : Optional.of("v" + k);
    }

    static <R> R apply(Function<String, R> f) {
        return f.apply("k");
    }

    static <K> List<Integer> sizes(Stream<K> keys) {
        return keys.map(k -> find(k).map(v -> List.of(v, v))).map(e -> e.get().size()).collect(Collectors.toList());
    }

    static CompletionStage<?> proceed() {
        return CompletableFuture.completedFuture("proceeded");
    }

    static CompletionStage<String> activate() {
        return CompletableFuture.completedFuture("active");
    }

    static CompletionStage<Void> step(String s) {
        return CompletableFuture.completedFuture(null);
    }

    static CompletionStage<String> handle(String method) {
        return CompletableFuture.completedStage(null)
                .thenComposeAsync(ignored -> switch (method) {
                    case "a", "b" -> step(method);
                    default -> CompletableFuture.failedStage(new IllegalArgumentException(method));
                })
                .handle((ignored, t) -> t == null ? "ok" : "failed");
    }

    public static void main(String[] args) throws Exception {
        System.out.println(sizes(Stream.of(1, 22)));
        Optional<ArrayList<String>> lists = apply(k -> find(k).map(v -> new ArrayList<String>(List.of(v))));
        System.out.println(lists.get());
        System.out.println(activate().thenCompose(state -> proceed().whenComplete((r, t) -> {}))
                .toCompletableFuture().get());
        System.out.println(handle("a").toCompletableFuture().get() + " " + handle("z").toCompletableFuture().get());
    }
}
