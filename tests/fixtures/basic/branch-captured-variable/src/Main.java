import java.util.*;
import java.util.function.*;

public class Main {
    static <T> T head(List<T> l) {
        return l.isEmpty() ? null : l.get(0);
    }

    static <T, R> List<R> map(List<T> l, Function<? super T, ? extends R> f) {
        List<R> r = new ArrayList<>();
        l.forEach(t -> r.add(f.apply(t)));
        return r;
    }

    static <T> T call(Supplier<T> s) {
        return s.get();
    }

    static String kind(Object o) {
        return "object";
    }

    static <T> String kind(List<T> l) {
        return "list";
    }

    static <T> String both(List<T> l, Object o) {
        return "list";
    }

    static String both(Object o, Collection<?> c) {
        return "object";
    }

    static String inLambda(boolean b, List<? extends List<? extends Number>> l) {
        return kind(call(() -> b ? l.get(0) : null)) + " " + both(call(() -> b ? l.get(0) : null), List.of(2));
    }

    static String all(int n, boolean b, List<? extends List<? extends Number>> l) {
        Number a = head(switch (n) { default -> l.get(0); });
        Number c = head(switch (n) { case 1 -> List.of(); default -> switch (n) { default -> l.get(0); }; });
        Number d = head(b ? List.of() : l.get(0));
        List<Integer> e = map(switch (n) { case 1 -> List.of(); default -> switch (n) { default -> l.get(0); }; }, x -> x.intValue());
        return a + " " + c + " " + d + " " + e;
    }

    public static void main(String[] args) {
        System.out.println(inLambda(true, List.of(List.of(1))));
        System.out.println(all(2, false, List.of(List.of(3, 4))));
    }
}
