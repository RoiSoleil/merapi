import java.util.*;

public class Main {
    static <T, S extends T> List<T> up(S s) {
        return new ArrayList<>(Collections.singletonList(s));
    }

    static <T> T id(T t) {
        return t;
    }

    static <T> List<T> same(List<T> l) {
        return l;
    }

    public static void main(String[] args) {
        List raw = List.of("raw");
        List<List<String>> a = id(up(raw));
        List<List<String>> b = same(up(raw));
        List<List<String>> c = up(raw);
        List<List<List<String>>> d = id(List.of(up(raw)));
        System.out.println(a + " " + b + " " + c + " " + d);
    }
}
