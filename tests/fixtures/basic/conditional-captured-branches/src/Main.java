import java.util.ArrayList;
import java.util.List;

public class Main {
    interface Box<T extends Comparable<T>> {
        T get();
    }

    record Full<T extends Comparable<T>>(T get) implements Box<T> {
    }

    static String take(List<? super Integer> list) {
        return "super ";
    }

    static String take(Object other) {
        return "object ";
    }

    static String bound(Comparable<?> value) {
        return "comparable ";
    }

    static String bound(Object value) {
        return "object ";
    }

    static String conditional(boolean b, List<? super Integer> x, List<? super Integer> y) {
        var z = b ? x : y;
        return take(z) + take(x);
    }

    static String nested(int i, List<? super Integer> x, List<Integer> y) {
        var z = switch (i) {
            case 0 -> x;
            case 1 -> (i > 0 ? y : x);
            default -> {
                yield y;
            }
        };
        return take(z) + take(i > 0 ? x : y);
    }

    static String elements(boolean b, List<? super Integer>[] x, List<? super Integer>[] y) {
        var z = b ? x[0] : y[0];
        return take(z);
    }

    static String nothing(boolean b, List<? super Integer> x) {
        var z = b ? x : null;
        return take(z);
    }

    static String members(boolean b, Box<? super Integer> x, Box<String> y) {
        var z = b ? x : y;
        return bound(z.get()) + bound((b ? y : x).get());
    }

    static String loop(boolean b, List<? extends Integer> x, List<? extends Long> y) {
        long sum = 0;
        for (var n : b ? x : y) {
            sum += n.longValue();
        }
        return sum + " " + (b ? x : y).get(0).intValue();
    }

    @SuppressWarnings("unchecked")
    public static void main(String[] args) {
        List<Integer> one = new ArrayList<>(List.of(1));
        List<? super Integer>[] array = new List[] {one};
        System.out.println(conditional(true, one, one) + nested(1, one, one));
        System.out.println(elements(true, array, array) + nothing(true, one));
        System.out.println(members(true, new Full<>(1), new Full<>("a")));
        System.out.println(loop(true, one, List.of(2L)));
    }
}
