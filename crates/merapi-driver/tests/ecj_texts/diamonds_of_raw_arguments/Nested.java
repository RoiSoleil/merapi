import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Deque;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.TreeSet;
import java.util.Vector;
import java.util.concurrent.Future;

class Nested {
    static class Pair<K, V> {
        Pair(K k, V v) {}
        K k() { return null; }
    }
    static class Kept extends LinkedHashSet {}
    static Future raw() { return null; }
    static List list() { return null; }
    static <T> List<T> same(List<T> l) { return l; }
    List<String> diamond(List l) { return new ArrayList<>(new HashSet<>(l)); }
    List<String> call(List l) { return new ArrayList<>(same(l)); }
    void variables(List<Pair<String, Future<String>>> z) { z.add(new Pair<>("", raw())); }
    List<String> plain() { return new ArrayList<>(list()); }
    List<String> cast(List l) { return new ArrayList<>((Collection) same(l)); }
    List<String> parenthesized(List l) { return (new ArrayList<>((l))); }
    void anonymous(List l) { Object o = new Vector<>(l) { }; Object p = new Vector<>(l); }
    void read(Deque d, ArrayDeque r, TreeSet s, List l) {
        r.pop();
        Deque<String> a = new ArrayDeque<>(l);
        s.size();
        Set<String> b = new TreeSet<>(l);
    }
    Set<String> inherited(List l) { return new LinkedHashSet<>(l); }
    void cells(List l) {
        class Cell<T> { Cell(List<T> l) {} T t() { return null; } }
        Cell<String> a = new Cell<>(l);
        Cell<String> b = new Cell<>(l);
    }
    void cells2(List l) {
        class Cell<T> { Cell(List<T> l) {} T t() { return null; } }
        Cell<String> a = new Cell<>(l);
        Cell<String> b = new Cell<>(l);
    }
    Set<String> field = new HashSet<>(list());
}
