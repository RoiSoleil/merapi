import java.io.IOException;
import java.util.function.Supplier;

public class Main {
    interface CheckedSupplier<O, T extends Throwable> {
        O get() throws T;
    }

    static <R, T extends Throwable> R attempt(CheckedSupplier<R, T> s) throws T {
        return s.get();
    }

    static <R, X extends Throwable> R rethrow(R r, Supplier<X> s) throws X {
        return r;
    }

    static <R> R io(R r) throws IOException {
        return r;
    }

    static String inferred() throws IOException {
        return attempt(() -> rethrow("a", IOException::new));
    }

    static String conditional(boolean b) {
        return attempt(() -> {
            try {
                return b ? io("c") : io("d");
            } catch (IOException e) {
                return "caught";
            }
        });
    }

    static String parenthesized() {
        return attempt(() -> {
            try {
                return (io("p"));
            } catch (IOException e) {
                return "caught";
            }
        });
    }

    interface A {
        CharSequence get();
    }

    interface B {
        String get() throws IOException;
    }

    static <T extends A & B> String both(T t) {
        return t.get();
    }

    static final class AB implements A, B {
        public String get() {
            return "ab";
        }
    }

    public static void main(String[] args) throws IOException {
        System.out.println(inferred());
        System.out.println(conditional(true));
        System.out.println(parenthesized());
        System.out.println(both(new AB()));
    }
}
