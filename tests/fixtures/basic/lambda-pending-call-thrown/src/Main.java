import java.io.IOException;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.concurrent.Callable;
import java.util.function.Supplier;

public class Main {
    interface CheckedSupplier<O, T extends Throwable> {
        O get() throws T;
    }

    static <R, T extends Throwable> R attempt(CheckedSupplier<R, T> s) throws T {
        return s.get();
    }

    static String io() throws IOException {
        return "x";
    }

    static <X extends Throwable> String thrower(String s, Supplier<X> x) throws X {
        return s;
    }

    static <T> T call(Callable<T> c) throws IOException, InterruptedException {
        try {
            return c.call();
        } catch (IOException | InterruptedException | RuntimeException e) {
            throw e;
        } catch (Exception e) {
            throw new IOException(e);
        }
    }

    static List<String> impls() throws IOException {
        return List.of("leader");
    }

    static String receiver() throws IOException {
        return attempt(() -> Optional.ofNullable(impls().iterator().next())
                .orElseThrow(() -> new IllegalStateException("none")));
    }

    static String argument() throws IOException {
        return attempt(() -> Objects.requireNonNullElse(io(), "y"));
    }

    static String nestedLambdaArgument() throws IOException {
        return attempt(() -> thrower(io(), () -> new IllegalStateException()));
    }

    static Optional<String> mapped() throws IOException {
        return attempt(() -> Optional.of(io()).map(s -> s + "!"));
    }

    static String caught() throws IOException {
        return attempt(() -> {
            try {
                return call(() -> io() + "c");
            } catch (InterruptedException e) {
                throw new IllegalStateException(e);
            } catch (Exception e) {
                if (e instanceof IOException io) {
                    throw io;
                }
                throw new IllegalStateException(e);
            }
        });
    }

    static String uncaught() throws Exception {
        return attempt(() -> call(() -> "u"));
    }

    public static void main(String[] args) throws Exception {
        try {
            System.out.println(receiver());
            System.out.println(argument());
            System.out.println(nestedLambdaArgument());
            System.out.println(mapped().get());
            System.out.println(caught());
            System.out.println(uncaught());
        } catch (IOException e) {
            System.out.println("io " + e);
        }
    }
}
