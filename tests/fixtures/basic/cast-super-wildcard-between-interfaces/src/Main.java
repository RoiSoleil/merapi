import java.util.*;

public class Main {
    static boolean same(List<? super Integer> l, Set<String> s) {
        return l == s;
    }

    static Object cast(Object o) {
        List<? super Integer> l = new Both();
        Object a = (Set<String>) l;
        Object b = (Set<? extends String>) l;
        ArrayList<? super Integer> c = new Both();
        Object d = (Set<String>) c;
        return a == b && a != d;
    }

    static class Both extends ArrayList<Object> implements Set<Object> {
        public Spliterator<Object> spliterator() {
            return super.spliterator();
        }
    }

    public static void main(String[] args) {
        System.out.println(cast(null));
        System.out.println(same(new ArrayList<Number>(), new HashSet<>()));
    }
}
