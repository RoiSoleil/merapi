import java.lang.annotation.*;
import java.util.*;
import java.util.function.*;
import org.nulls.*;

public class Main {
    @Target(ElementType.TYPE_USE) @interface Here { }

    static class Memo<F extends @Nullable Object, T extends @Nullable Object> {
        Function<? super F, ? extends @Nullable T> f;
        Predicate<@Nullable T> p;
        Map<@NonNull F, ? super @NonNull T> m;
        @Nullable T[] a;
        T @Nullable [] b;
        List<@Nullable T @Nullable []> c;
        List<? extends @Here T[]> d;
        java.util.@Nullable List<java.util.@Here Map<@Nullable F, @Here T>> q;
        Memo<@Nullable F, @Nullable T>.@Nullable Inner i;

        class Inner {
            @Nullable T t;
            List<@Nullable F> l;
        }

        <X extends @Nullable T> @Nullable X pick(Function<? super @Nullable F, ? extends @Nullable X> g, @Nullable F v) {
            @Nullable X x = g.apply(v);
            List<@Nullable X> xs = new ArrayList<@Nullable X>();
            xs.add(x);
            for (@Nullable X y : xs) {
                x = (@Nullable X) y;
            }
            Function<@Nullable X, @Nullable X> id = (@Nullable X y) -> y;
            Object o = (List<@Here X>) xs;
            Supplier<List<@Nullable X>> s = ArrayList<@Nullable X>::new;
            s.get().add(Main.<@Nullable X>same(x));
            return o instanceof List<?> r && r.size() == 1 ? id.apply(x) : null;
        }

        @Nullable T run(@Nullable F v) {
            return f == null ? null : f.apply(v);
        }
    }

    static <T extends @Nullable Object> @Nullable T same(@Nullable T t) {
        class Local<Y extends @Nullable Object> {
            @Nullable Y y;
            List<@Nullable T> ts = new ArrayList<@Nullable T>() { };
        }
        return new Local<@Nullable T>().ts.isEmpty() ? t : null;
    }

    static <E extends Exception> void rethrow(Callable2<? extends @Nullable Object, @Here E> c) throws @Here E {
        try {
            c.call();
        } catch (@Here RuntimeException e) {
            throw e;
        }
    }

    interface Callable2<V extends @Nullable Object, E extends Exception> {
        @Nullable V call() throws @Here E;
    }

    record Box<@Here T extends @Nullable Object>(@Nullable T value, List<@Nullable T> rest) { }

    public static void main(String[] args) throws Exception {
        Memo<String, Integer> m = new Memo<>();
        m.f = String::length;
        System.out.println(m.run("abc"));
        System.out.println(m.<Integer>pick(s -> 4, "x"));
        System.out.println(new Box<@Nullable String>("v", List.of()).value());
        Main.<RuntimeException>rethrow(() -> null);
        Map.@Nullable Entry<@Nullable String, Map.@Here Entry<String, Integer>> e = null;
        System.out.println(e);
    }
}
