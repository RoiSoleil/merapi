import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
    static <R> R get(Supplier<R> s) {
        return s.get();
    }

    static <T, R> R apply(Function<T, R> f, T t) {
        return f.apply(t);
    }

    static <T> T id(T t) {
        return t;
    }

    static <T> List<T> one(T t) {
        List<T> out = new ArrayList<>();
        out.add(t);
        return out;
    }

    @SafeVarargs
    static <T> List<T> many(T... ts) {
        return Arrays.asList(ts);
    }

    static String kind(long l) {
        return "long " + l;
    }

    static <T> String kind(T t) {
        return "ref " + t;
    }

    static <T extends Comparable<? super T>> T max(Collection<? extends T> c) {
        T best = null;
        for (T t : c) {
            if (best == null || t.compareTo(best) > 0) {
                best = t;
            }
        }
        return best;
    }

    public static void main(String[] args) {
        List<String> a = get(() -> {
            List<String> l = id(List.of());
            return id(l);
        });
        Integer b = get(() -> {
            int i = id(41);
            return id(i + 1);
        });
        List<Integer> c = apply(x -> {
            List<Integer> l = one(x);
            l.addAll(many(x, 2, 3));
            return l;
        }, 1);
        String d = apply(x -> kind(x) + " / " + kind(Integer.valueOf(x)), 7);
        Number e = get(() -> max(many(3, 9, 4)));
        List<? extends Number> f = get(() -> {
            List<? extends Number> w = one(2.5);
            return id(w);
        });
        System.out.println(a + " " + b + " " + c + " " + d + " " + e + " " + f);
    }
}
