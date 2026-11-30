import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class Main {
    static class Wrapper<T> {
        final CompletableFuture<T> delegate;
        final T value;
        final Consumer<T> listener;

        Wrapper(T value) {
            this.value = value;
            this.delegate = CompletableFuture.completedFuture(value);
            this.listener = v -> System.out.println("listener " + v);
        }
    }

    static <T> Function<Throwable, T> ignoreErrors() {
        return t -> null;
    }

    static int allOf(Wrapper<?>... ws) {
        CompletableFuture<?>[] futures =
                Arrays.stream(ws).map(w -> w.delegate).toArray(CompletableFuture[]::new);
        return futures.length;
    }

    static List<Object> values(List<Wrapper<?>> ws) {
        return ws.stream().map(w -> w.value).collect(Collectors.toList());
    }

    static List<Object> listeners(List<List<Wrapper<?>>> groups) {
        List<Object> out = new ArrayList<>();
        groups.forEach(g -> g.stream().map(w -> w.listener).forEach(out::add));
        return out;
    }

    static int exceptionally(List<CompletableFuture<?>> futures) {
        return futures.stream().map(f -> f.exceptionally(ignoreErrors())).toArray(CompletableFuture[]::new).length;
    }

    static CompletionStage<?> compose(List<CompletionStage<?>> stages) {
        CompletionStage<?> ret = CompletableFuture.completedFuture(null);
        for (CompletionStage<?> stage : stages) {
            ret = ret.thenCompose(v -> {
                try {
                    return stage.exceptionally(err -> null);
                } catch (RuntimeException e) {
                    return CompletableFuture.completedFuture(null);
                }
            });
        }
        return ret;
    }

    static <R> Stream<? extends R> mapPartial(Stream<String> s, Function<? super String, ? extends Optional<? extends R>> mapper) {
        return s.map(value -> mapper.apply(value).orElse(null)).filter(Objects::nonNull);
    }

    public static void main(String[] args) throws Exception {
        List<Wrapper<?>> ws = List.of(new Wrapper<>("a"), new Wrapper<>(2));
        System.out.println(allOf(ws.toArray(new Wrapper<?>[0])));
        System.out.println(values(ws));
        for (Object l : listeners(List.of(ws))) {
            @SuppressWarnings("unchecked")
            Consumer<Object> c = (Consumer<Object>) l;
            c.accept("x");
        }
        System.out.println(exceptionally(List.of(CompletableFuture.completedFuture(1))));
        System.out.println(compose(List.of(CompletableFuture.completedFuture("s"))).toCompletableFuture().get());
        System.out.println(mapPartial(Stream.of("1", "", "3"), v -> v.isEmpty() ? Optional.empty() : Optional.of(v.length()))
                .collect(Collectors.toList()));
    }
}
