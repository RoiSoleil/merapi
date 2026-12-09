import java.util.ArrayList;
import java.util.List;

class R {
    static class Box<T> {}

    static class Other<T> {}

    boolean test(Object o, List<String> l, Box<String> b) {
        return o instanceof ArrayList<String>
            && l instanceof ArrayList<String>
            && b instanceof Other<String>
            && l instanceof ArrayList<Integer>;
    }
}
