import java.util.ArrayList;
import java.util.Collection;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeSet;

class Creations {
    static class Holder<T> {
        Holder(List<T> l) {}
        <U> Holder(U u, List<U> l) {}
        @SafeVarargs Holder(int i, List<T>... l) {}
    }
    static class Getter<T> {
        Getter(List<T> l) {}
        T get() { return null; }
    }
    static void take(List<String> l) {}
    void first(List l, Map m) {
        List<String> a = new ArrayList<>(l);
        Map<String, String> b = new HashMap<>(m);
        take(new ArrayList<>(l));
    }
    List<String> second(List l, Map m, Collection c) {
        Map<String, String> b = new HashMap<>(m);
        TreeSet<String> s = new TreeSet<>(c);
        return new ArrayList<>(l);
    }
    void own(List l) {
        Holder<String> a = new Holder<>(l);
        Holder<String> b = new Holder<>(l);
        Holder<String> c = new Holder<>("", l);
        Holder<String> d = new Holder<>(1, l, l);
        Getter<String> e = new Getter<>(l);
        Getter<String> f = new Getter<>(l);
    }
    @SuppressWarnings("unchecked")
    void quiet(List l) {
        List<String> a = new ArrayList<>(l);
    }
    void explicit(List l, List<?> w, List<String> s) {
        List<String> a = new ArrayList<String>(l);
        List<Object> b = new ArrayList<>(w);
        List<String> c = new ArrayList<>(s);
    }
}
