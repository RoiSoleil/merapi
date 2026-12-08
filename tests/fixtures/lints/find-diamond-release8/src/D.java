import java.util.*;
class D {
    static class Foo<X extends Number> {
        Foo() {}
        Foo(X x) {}
    }
    Foo<Number> field = new Foo<Number>(1);
    List<String> other = new ArrayList<String>(), more = new ArrayList<String>() {};
    void assign() {
        Foo<Number> f1 = new Foo<Number>(1);
        Foo<?> f2 = new Foo<Number>();
        Foo<?> f3 = new Foo<Integer>();
        Foo<Number> f4 = new Foo<Number>(1) {};
        Foo<?> f5 = new Foo<Number>() {};
        Foo<?> f6 = new Foo<Integer>() {};
        Map<String, List<Integer>> m = new HashMap<String, List<Integer>>();
        Object o = new ArrayList<String>();
    }
    void call() {
        gn(new Foo<Number>(1));
        gw(new Foo<Number>());
        gw(new Foo<Integer>());
        gn(new Foo<Number>(1) {});
        gw(new Foo<Number>() {});
        gw(new Foo<Integer>() {});
        if (new ArrayList<String>().isEmpty()) {
            while (new HashSet<String>().isEmpty()) {
                Runnable r = () -> { List<String> l = new ArrayList<String>(); };
            }
        }
    }
    void gw(Foo<?> fw) { }
    void gn(Foo<Number> fn) { }
}
