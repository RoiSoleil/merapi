import java.util.*;
import java.util.function.*;

public class Main {
    static <T> T head(List<T> l) {
        return l.get(0);
    }

    static <T> T get(Supplier<T> s) {
        return s.get();
    }

    static <T> T id(T t) {
        return t;
    }

    static String all(int n, boolean b, List<? extends String> w, Map<String, ? super Integer> m) {
        String a = head(switch (n) { case 1 -> null; default -> w; });
        List<? extends String> c = id(switch (n) { default -> w; });
        List<? extends String> d = get(() -> switch (n) { default -> { yield (w); } });
        List<String> e = new ArrayList<>(switch (n) { default: yield w; });
        String f = head(b ? null : switch (n) { default -> w; });
        Set<? extends Map.Entry<String, ?>> g = new HashSet<>(switch (n) { default -> m.entrySet(); });
        return a + c + d + e + f + g;
    }

    public static void main(String[] args) {
        System.out.println(all(2, false, List.of("w"), Map.of("k", 1)));
    }
}
