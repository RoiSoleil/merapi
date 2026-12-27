import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;

class After {
    void m(List l) {
        List<String> a = new ArrayList<>(l);
        ArrayDeque raw = new ArrayDeque();
        raw.add("");
        Deque<String> d = new ArrayDeque<>(l);
    }
}
