package p;

import java.util.function.Consumer;
import java.util.function.Function;
import java.util.function.IntConsumer;
import java.util.function.Supplier;

public class O {
    void a(Consumer<String> c) {
    }

    void a(IntConsumer c) {
    }

    void b(Supplier<String> s) {
    }

    void b(Runnable r) {
    }

    void c(Function<String, String> f, int x) {
    }

    void c(Consumer<String> f, int x) {
    }

    void d(Consumer<String> f, String x) {
    }

    void d(IntConsumer f, Integer x) {
    }

    @SuppressWarnings("overloads")
    void e(Consumer<String> c) {
    }

    void e(IntConsumer c) {
    }

    <T> void f(Consumer<T> c) {
    }

    <T> void f(Function<T, T> c) {
    }

    void g(Consumer<String>... c) {
    }

    void g(IntConsumer c, IntConsumer d) {
    }

    static class Sub extends O {
        void a(Consumer<String> c) {
        }
    }

    interface I1 {
        void h(Consumer<String> c);
    }

    interface I2 {
        void h(IntConsumer c);
    }

    abstract static class Both implements I1, I2 {
    }

    abstract static class Both2 implements I1, I2 {
        public void h(IntConsumer c) {
        }
    }
}
