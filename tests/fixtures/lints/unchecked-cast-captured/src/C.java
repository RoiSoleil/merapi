import java.util.List;
import java.util.Set;

class C {
    Set<?> z;

    List<? extends Number> numbers() {
        return null;
    }

    void m() {
        Set<String> a = (Set<String>) z;
        List<Integer> b = (List<Integer>) numbers();
        Set<String> c = (Set<String>) (Set<?>) z;
    }
}
