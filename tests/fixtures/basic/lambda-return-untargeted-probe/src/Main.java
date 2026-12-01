import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
    static <T, R> R apply(Function<T, R> f, T t) {
        return f.apply(t);
    }

    static <R> R get(Supplier<R> s) {
        return s.get();
    }

    static <T> T id(T t) {
        return t;
    }

    public static void main(String[] args) {
        boolean b = args.length == 0;
        List<String> a = apply(x -> b ? List.of() : List.of(x), "a");
        Function<String, List<String>> f = x -> b ? List.of() : List.of();
        List<String> c = get(() -> b ? List.of() : List.of("c"));
        List<String> d = apply(x -> switch (x.length()) {
            case 0 -> List.of();
            default -> List.of(x);
        }, "dd");
        List<String> e = apply(x -> {
            if (b) {
                return id(List.of());
            }
            return List.of(x);
        }, "e");
        System.out.println(a + " " + f.apply("f") + " " + c + " " + d + " " + e);
    }
}
