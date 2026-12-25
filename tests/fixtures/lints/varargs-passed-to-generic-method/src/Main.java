import java.util.Arrays;
import java.util.List;

class Main {
    @SafeVarargs
    static <T> List<T> list(T... ts) {
        return Arrays.asList(ts);
    }

    @SafeVarargs
    static void plain(List<String>... lists) {
        same(lists);
    }

    @SafeVarargs
    static void same(List<String>... lists) {}
}
