import java.util.function.BiConsumer;
import java.util.function.Consumer;
import java.util.function.Function;

public class Main {
    static class AugBi<A, B> implements BiConsumer<A, B> {
        final BiConsumer<A, B> delegate;

        AugBi(BiConsumer<A, B> delegate) {
            this.delegate = delegate;
        }

        public void accept(A a, B b) {
            delegate.accept(a, b);
        }

        AugBi<A, B> andThen(Runnable r) {
            return new AugBi<>((a, b) -> {
                delegate.accept(a, b);
                r.run();
            });
        }
    }

    static class Aug<A> implements Consumer<A> {
        final Consumer<A> delegate;

        Aug(Consumer<A> delegate) {
            this.delegate = delegate;
        }

        public void accept(A a) {
            delegate.accept(a);
        }
    }

    static <T, R> AugBi<T, R> run(BiConsumer<T, R> f) {
        return new AugBi<>(f);
    }

    static <T> Aug<T> run(Consumer<T> f) {
        return new Aug<>(f);
    }

    static String kind(Function<Entry, String> f) {
        return "function";
    }

    static String kind(Consumer<Entry> c) {
        return "consumer";
    }

    static class Entry {
        boolean enabled;
        String name;

        void setEnabled(boolean b) {
            enabled = b;
        }

        void setName(String n) {
            name = n;
        }

        static void reset(Entry e) {
            e.name = "reset";
        }

        String describe() {
            return name + ":" + enabled;
        }
    }

    public static void main(String[] args) {
        Entry e = new Entry();
        BiConsumer<Entry, Boolean> enable = run(Entry::setEnabled).andThen(() -> System.out.println("dirty"));
        enable.accept(e, true);
        BiConsumer<Entry, String> rename = run(Entry::setName).andThen(() -> System.out.println("renamed"));
        rename.accept(e, "x");
        System.out.println(e.describe());
        run(Entry::reset).accept(e);
        System.out.println(e.describe());
        System.out.println(kind(Entry::reset));
    }
}
