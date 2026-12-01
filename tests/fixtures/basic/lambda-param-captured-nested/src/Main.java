import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;
import java.util.function.Function;

public class Main {
    interface Pub<T> {
        List<T> items();
    }

    static class Fx<T> implements Pub<T> {
        final List<T> items;

        Fx(List<T> items) {
            this.items = items;
        }

        public List<T> items() {
            return items;
        }

        static <T> Fx<T> from(Pub<? extends T> p) {
            return new Fx<>(new ArrayList<T>(p.items()));
        }

        <V> Fx<V> map(Function<? super T, ? extends V> f) {
            List<V> out = new ArrayList<>();
            for (T t : items) {
                out.add(f.apply(t));
            }
            return new Fx<>(out);
        }

        <R> Fx<R> flatMap(Function<? super T, ? extends Pub<? extends R>> f) {
            List<R> out = new ArrayList<>();
            for (T t : items) {
                out.addAll(f.apply(t).items());
            }
            return new Fx<>(out);
        }

        Fx<T> peek(Consumer<? super T> c) {
            items.forEach(c);
            return this;
        }
    }

    static final List<Object> seen = new ArrayList<>();

    void add(Object o) {
        seen.add(o);
    }

    Fx<?> a(Pub<? extends Pub<? extends CharSequence>> nested) {
        return Fx.from(nested).flatMap(body -> Fx.from(body).map(b -> { add(b); return b; }));
    }

    Fx<?> b(Pub<? extends Pub<? extends CharSequence>> nested) {
        return Fx.from(nested).map(p -> Fx.from(p).peek(this::add).peek(this::add));
    }

    public static void main(String[] args) {
        Main m = new Main();
        Fx<Fx<String>> nested = new Fx<>(List.of(new Fx<>(List.of("x", "y")), new Fx<>(List.of("z"))));
        System.out.println(m.a(nested).items());
        System.out.println(m.b(nested).items().size());
        System.out.println(seen);
    }
}
