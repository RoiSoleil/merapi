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

    static String caughtInferred() {
        return attempt(() -> {
            try {
                return rethrow("a", IOException::new);
            } catch (Exception e) {
                return "caught";
            }
        });
    }

    interface A {
        String get() throws IOException;
    }

    interface B {
        String get();
    }

    static <T extends Object & A & B> String both(T t) {
        return t.get();
    }

    static final class AB implements A, B {
        public String get() {
            return "ab";
        }
    }

    static class Outer {
        static class Inner {
            int Outer = 3;
            int x = 7;

            Runnable task() {
                return new Runnable() {
                    public void run() {
                        System.out.println(Outer.Inner.this.x);
                    }
                };
            }
        }
    }

    static class User {
        int Outer = 1;

        void go() {
            new Outer.Inner().task().run();
        }
    }

    public static void main(String[] args) {
        System.out.println(caughtInferred());
    }
}
