import java.util.List;
import java.util.Set;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
    static <T> String pick(Supplier<List<T>> s) {
        return "list " + s.get();
    }

    static <T> String pick(Function<String, Set<T>> f) {
        return "set " + f.apply("s");
    }

    static <T> String fill(Supplier<List<T>> s, T t) {
        List<T> l = s.get();
        return "fill " + l + " " + t;
    }

    static <T> String fill(Supplier<Set<T>> s, T t, T u) {
        return "fill set " + s.get() + " " + t + u;
    }

    static <T> T id(T t) {
        return t;
    }

    static <T> List<T> listOf(T t) {
        return List.of(t);
    }

    static <T> Set<T> setOf(T t) {
        return Set.of(t);
    }

    public static void main(String[] args) {
        System.out.println(pick(() -> id(listOf(1))));
        System.out.println(pick(x -> id(setOf(x))));
        System.out.println(pick(() -> {
            List<String> l = id(listOf("a"));
            return id(l);
        }));
        System.out.println(fill(() -> id(listOf(2)), 3));
        System.out.println(fill(() -> id(setOf(4)), 5, 6));
        int[] arr = id(new int[] {7});
        Supplier<int[]> sa = () -> id(arr);
        System.out.println(sa.get()[0]);
    }
}
