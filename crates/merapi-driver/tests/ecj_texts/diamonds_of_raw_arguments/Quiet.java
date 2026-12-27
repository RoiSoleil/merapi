import java.util.HashSet;
import java.util.LinkedList;
import java.util.List;
import java.util.Set;

class Quiet {
    @SuppressWarnings("unchecked")
    void first(List l, Set raw) {
        List<String> a = new LinkedList<>(l);
        raw.add("");
    }
    void second(List l) {
        List<String> a = new LinkedList<>(l);
        Set<String> b = new HashSet<>(l);
        Set<String> c = new HashSet<>(l);
    }
}
