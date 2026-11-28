import java.io.IOException;
import java.io.UnsupportedEncodingException;
import java.net.BindException;
import java.util.List;
import java.util.Optional;
import java.util.function.BiFunction;
import java.util.function.Function;

public class Rethrow {
    interface FailableFunction<T, R, E extends Throwable> { R apply(T t) throws E; }
    interface ThrowingFunction<T, R, E extends Exception> { R apply(T t) throws E; }
    interface ThrowingBiFunction<T, U, R, E extends Exception> { R apply(T t, U u) throws E; }

    static <T, R, E extends Throwable> R apply(FailableFunction<T, R, E> f, T v) throws E { return f.apply(v); }
    static <T> T parse(T s) throws IOException { if (s == null) throw new IOException("p"); return s; }
    static <T> List<T> wrap(T t) throws IOException { return List.of(t); }
    static String createZ(String x) throws UnsupportedEncodingException, BindException { return x + "z"; }

    static <T, R, E extends Exception> Function<T, R> rethrowFunction(ThrowingFunction<T, R, E> function) throws E {
        return t -> {
            try {
                return function.apply(t);
            } catch (Exception e) {
                throw new RuntimeException(e);
            }
        };
    }

    static <T, U, R, E extends Exception> BiFunction<T, U, R> rethrowBiFunction(ThrowingBiFunction<T, U, R, E> function) throws E {
        return (t, u) -> {
            try {
                return function.apply(t, u);
            } catch (Exception e) {
                throw new RuntimeException(e);
            }
        };
    }

    interface ThrowableRunnable<E extends Throwable> { void compute() throws E; }
    static <E extends Exception> void computeException(ThrowableRunnable<E> process) throws E { process.compute(); }
    static <T, E extends Throwable> T compute(ThrowableRunnable<E> action) throws E { action.compute(); return null; }

    static void run() {
        computeException(() -> compute(() -> System.out.println("nested")));
        try {
            String a = apply(s -> parse(s), "a");
            String b = apply(s -> { return parse(s); }, "b");
            List<String> c = apply(s -> wrap(parse(s)), "c");
            System.out.println(a + b + c);
            apply(s -> parse(s), (String) null);
        } catch (IOException e) {
            System.out.println("io " + e.getMessage());
        }
        try {
            BiFunction<String, String, Optional<String>> function = rethrowBiFunction((x, y) -> {
                return Optional.of(x).map(rethrowFunction(z -> createZ(z)));
            });
            System.out.println(function.apply("q", "r").get());
        } catch (Exception ex) {
            System.out.println("unexpected");
        }
    }
}
