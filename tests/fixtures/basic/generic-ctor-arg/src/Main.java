import java.util.HashMap;
import java.util.Map;
public class Main {
    static class S {
        final int size;
        <V> S(Map<String, V> m) { size = m.size(); }
    }
    static String use(S s) { return "size " + s.size; }
    static <T> T id(T t) { return t; }
    public static void main(String[] args) {
        Map<String, String> values = new HashMap<>();
        values.put("a", "b");
        System.out.println(use(new S(values)));
        System.out.println(id(new S(values)).size);
        System.out.println(use(id(new S(new HashMap<String, Integer>()))));
    }
}
