import java.util.*;
import java.util.function.*;
class M {
    static <T> List<T> of(T t) { return null; }
    <Z> Z id(Z z) { return z; }
    void m() {
        List<String> a = M.<String>of("x");
        Object b = M.<Object>of("x");
        String c = this.<String>id("y");
        Collections.<String>emptyList();
        for (int i = 0; i < this.<Integer>id(3); i = this.<Integer>id(i + 1)) { }
        Runnable r = new Runnable() {
            public void run() { }
        };
        Function<String, Integer> f = new Function<String, Integer>() {
            public Integer apply(String s) { return s.length(); }
        };
        Comparator<String> cmp = new Comparator<String>() {
            int x;
            public int compare(String l, String r2) { return 0; }
        };
        Object o = new Object() {
            public String toString() { return ""; }
        };
        Runnable self = new Runnable() {
            public void run() { this.hashCode(); }
        };
        Supplier<Object> s = new Supplier<Object>() {
            public Object get() {
                return new Runnable() { public void run() { } };
            }
        };
    }
}
