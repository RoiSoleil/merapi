import java.util.*; import java.util.function.*;
class X<A> {
 record P(String t, List<String> l) implements Supplier<String>, Comparable<P> { public String get() { return t; } Runnable r() { return () -> System.out.println("x" + t); } public int compareTo(P p) { return 0; } P { Runnable q = () -> {}; } public String toString() { return "p"; } }
 record Q<B>(B b) implements Supplier<B> { public B get() { return b; } public B b() { return b; } static class N {} }
 void m() { class T { class U { class V {} } class G<Z> { class H {} } } class L extends T implements Comparable<T> { public int compareTo(T t) { return 0; } T.U.V v; T.G<A>.H h; <Z extends T> T f(Z z, T[] t) throws RuntimeException { T loc = z; T.U u2 = null; return loc; } } interface I { X.T2 z(); } enum F { A1; } }
 static class T2 { void k() { class T {} class L { T t; } } } class T3 { Object o = new Object() { class W {} W w; class Y extends W {} }; { class T {} class L { T t; } } }
}
