import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

class A {
    interface I { }
    interface L extends I { String toString(); }

    String calls(I i) { return i.toString() + i.hashCode() + i.equals(null) + i.getClass(); }
    String declared(L l) { return l.toString() + l.hashCode(); }
    String arrays(int[] x, Integer[] y) { return x.toString() + y.hashCode(); }
    <T extends I> int variable(T t) { return t.hashCode(); }
    void monitor(Runnable r) throws Exception { r.wait(); r.notify(); }
    String library(List<String> l, CharSequence s) { return l.toString() + s.toString() + l.equals(s); }
}

class B {
    void unbound() { Function<A.I, String> f = A.I::toString; }
}

class C {
    <T extends A.I & Runnable> void intersection(T t) {
        Function<T, String> f = T::toString;
        Function<T, Integer> g = T::hashCode;
    }
}

class D {
    <T extends A.I & Runnable> void bound(T t) { Supplier<String> s = t::toString; }
}

class E {
    void bound(A.I i) { Supplier<String> s = i::toString; }
}
