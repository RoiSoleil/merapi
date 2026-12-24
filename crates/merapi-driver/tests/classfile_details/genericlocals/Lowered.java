package genericlocals;
import java.util.*;
import java.util.function.*;
class Lowered<A extends Comparable<A>> {
    enum Color { RED, BLUE }
    static class In { private In() { } private int p; private static int q(int i) { return i; } private <Z> In(Z z, List<Z> l) { } }
    private int f; private A a; private static long g; private A get(A x) { return x; }
    void m(final A arg, Color c) throws Exception {
        final int k = arg.hashCode();
        class T { A v; int own = k; private T() { } private T(T o, int os) { } private int priv(T t) { return own; } class U { int z = own; private U(T t) { } } }
        class G<Z> { Z z; T t; G(T t, Z z, List<T> l) { this.t = t; this.z = z; } <Q extends T> Q id(Q q, G<Q> g) { T loc = q; G<T> gg = null; return q; } }
        new In(); new In("", new ArrayList<String>()); In i = new In(); i.p = 3; i.p++; In.q(2);
        T t = new T(); T t9 = t; T.U u = t.new U(t); t.priv(t);
        List<T> l = new ArrayList<T>(); l.add(t);
        for (T e : l) { T copy = e; copy.own++; }

        Runnable r = () -> { T in = t; f++; System.out.println(in.own + u.z + k); };
        Function<T, T.U> fn = (T p) -> { T.U q = p.new U(p); List<T> z = l; return q; };
        Function<T, T> fi = p -> p; BiFunction<T, List<T>, T> bi = (p, ps) -> { T w = ps.get(0); return w; };
        Supplier<T> s = T::new; UnaryOperator<T> self = UnaryOperator.identity();
        Supplier<Object> ser = (Supplier<Object> & java.io.Serializable) () -> arg;
        assert k > 0 : t;
        switch (c) { case RED: T sw = t; sw.own = 1; break; default: g++; }
        Object o = new Object() { T x = t; T y(T p) { T z = p; f++; get(arg); return z; } class W { T b; W self(W w) { return w; } } W w; };
        try (AutoCloseable ac = () -> { T n = t; n.own = 2; }) { T e = t; e.own = 4; } catch (IllegalStateException | IllegalArgumentException e) { T h = t; h.own = 5; } finally { T fin = t; fin.own = 6; }
        r.run();
    }
    static void st() { class T { } T t = new T(); Function<T, T> f = p -> { T q = p; return q; }; f.apply(t); }
}
