import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.function.BiFunction;
import java.util.function.Function;
import java.util.function.Predicate;
import java.util.function.Supplier;

public class Main {
    interface Attr<A> {}

    record SA() implements Attr<SA> {}

    record RA() implements Attr<RA> {}

    record State(String name, boolean ok) {}

    static <T> T id(T t) {
        return t;
    }

    static String describe(BiFunction<String, String, Map<String, Object>> f) {
        return String.valueOf(f.apply("r", "drop").get("permitted"));
    }

    static String permissions(String action) {
        return describe((r, a) -> switch (action) {
            case "drop" -> Map.of("permitted", "no", "note", "none");
            case "create" -> Map.of("permitted", "unknown");
            default -> Map.of("permitted", "yes");
        });
    }

    static Predicate<State> filter(String field, String value) {
        Predicate<State> predicate = s -> true;
        predicate = predicate.and(switch (field) {
            case "name" -> state -> state.name().equalsIgnoreCase(value);
            case "ok" -> state -> state.ok() == Boolean.parseBoolean(value);
            default -> throw new IllegalArgumentException(field);
        });
        return predicate;
    }

    static CompletableFuture<String> recover(CompletableFuture<String> source, Supplier<CompletableFuture<String>> retry) {
        return source
                .exceptionallyCompose(e -> switch (e.getCause()) {
                    case IllegalStateException ise -> retry.get().thenApply(s -> s + ":" + ise.getMessage());
                    case null, default -> CompletableFuture.failedFuture(e);
                })
                .thenApply(entity -> entity + "!");
    }

    static CompletableFuture<String> handle(CompletableFuture<String> discovered, String failure, String cached) {
        return discovered.<CompletableFuture<String>>handle((value, error) -> {
            if (error != null) {
                return CompletableFuture.<String>failedFuture(error);
            }
            return switch (failure) {
                case "unchanged" -> CompletableFuture.completedFuture(cached);
                default -> CompletableFuture.failedFuture(new IllegalStateException(failure));
            };
        }).thenCompose(Function.identity());
    }

    static Runnable nested(int k) {
        return id(switch (k) {
            case 0 -> () -> System.out.println("zero");
            case 1 -> {
                int j = k + 1;
                yield () -> System.out.println("one " + j);
            }
            default -> k > 5 ? () -> System.out.println("big") : () -> System.out.println("small");
        });
    }

    static Function<Object, String> byType(Object o) {
        return id(switch (o) {
            case String s -> x -> s + x;
            case Integer i -> x -> i + "/" + x;
            default -> x -> "?" + x;
        });
    }

    static List<Attr<?>> remap(List<Attr<?>> in) {
        return in.stream().map(atr -> switch (atr) {
            case SA sa -> new SA();
            case RA ra -> new RA();
            default -> atr;
        }).toList();
    }

    static List<Attr<?>> remapIf(List<Attr<?>> in, boolean b) {
        return in.stream().map(atr -> b ? new SA() : atr).toList();
    }

    public static void main(String[] args) throws Exception {
        System.out.println(permissions("drop") + " " + permissions("other"));
        System.out.println(filter("name", "A").test(new State("a", false)) + " " + filter("ok", "true").test(new State("a", false)));
        System.out.println(recover(CompletableFuture.failedFuture(new IllegalStateException("bad")),
                () -> CompletableFuture.completedFuture("retry")).get());
        System.out.println(handle(CompletableFuture.completedFuture("v"), "unchanged", "cached").get());
        nested(0).run();
        nested(1).run();
        nested(9).run();
        nested(2).run();
        System.out.println(byType("s").apply(1) + " " + byType(4).apply(2) + " " + byType(4.0).apply(3));
        System.out.println(remap(List.of(new SA(), new RA())) + " " + remapIf(List.of(new RA()), true));
    }
}
