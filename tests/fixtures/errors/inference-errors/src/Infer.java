import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Objects;

public class Infer {
    static <T extends Number> T num(T t) {
        return t;
    }

    static <T> void same(T a, List<T> b) {
    }

    void run() {
        List<String> a = Arrays.asList(1, 2);
        String b = Collections.max(new ArrayList<Integer>());
        Integer c = Objects.requireNonNull("x");
        num("text");
        same("s", new ArrayList<Integer>());
        List<Integer> d = new ArrayList<>("nope");
        List<int> e = new ArrayList<>();
    }
}
