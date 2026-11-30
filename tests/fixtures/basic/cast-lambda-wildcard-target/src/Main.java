import java.util.Optional;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
    static class Mono<T> {
        final T value;

        Mono(T value) {
            this.value = value;
        }

        static <T> Mono<T> fromRunnable(Runnable r) {
            r.run();
            return new Mono<>(null);
        }

        static <T> Mono<T> defer(Supplier<? extends Mono<? extends T>> f) {
            return new Mono<T>(f.get().value);
        }

        <R> Mono<R> map(Function<? super T, ? extends R> mapper) {
            return new Mono<>(value == null ? null : mapper.apply(value));
        }

        Mono<T> switchIfEmpty(Mono<? extends T> alternate) {
            return value != null ? this : new Mono<T>(alternate.value);
        }
    }

    static Object handler = "handler";

    static Mono<?> route(String r) {
        return Mono.defer(() -> new Mono<>(r)
                .map((Function<String, ?>) s -> {
                    System.out.println("mapping " + s);
                    return handler;
                })
                .switchIfEmpty(Mono.fromRunnable(() -> System.out.println("no route"))));
    }

    public static void main(String[] args) {
        System.out.println(route("a").value);
        System.out.println(route(null).value);
        Object o = ((Function<String, ?>) s -> s.length()).apply("abc");
        System.out.println(o);
        System.out.println(Optional.of("x").map((Function<String, ?>) s -> s + "!").get());
    }
}
