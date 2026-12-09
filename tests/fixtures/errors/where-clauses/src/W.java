import java.util.*;
class W<T extends Number> {
    T t;
    <U> U id(U u) { return u; }
    void m(List<? extends T> l, String s) {
        t = s;
        String x = t;
        Integer i = id(s);
        List<?> q = l;
        q.add(s);
        Object o = (Runnable & Comparable<String>) null;
        int k = (Runnable & Comparable<String>) null;
        id(1).foo();
        t.bar();
    }
}
