package p;

import java.util.Spliterator;
import java.util.function.BiConsumer;
import java.util.function.BiFunction;
import java.util.function.Consumer;
import java.util.function.IntConsumer;
import java.util.function.Predicate;

public abstract class Q implements Spliterator.OfInt {
    interface Gen<T> {
        void take(Consumer<T> c);
    }

    abstract static class Impl implements Gen<String> {
        abstract void take(Predicate<String> p);
    }

    @SuppressWarnings("overloads")
    static class Quiet {
        void x(Consumer<String> c) {
        }

        void x(IntConsumer c) {
        }
    }

    static class Two {
        void y(BiConsumer<String, String> c) {
        }

        void y(BiFunction<String, String, String> f) {
        }

        void y(Consumer<String> c) {
        }

        static void z(Consumer<String> c) {
        }

        static void z(IntConsumer c) {
        }
    }

    static class Three extends Two {
        void y(IntConsumer c) {
        }
    }
}
