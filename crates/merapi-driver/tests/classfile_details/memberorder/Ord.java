package memberorder;

import java.util.function.*;
enum Ord {
    A {
        int m() { return 1; }
    },
    B;
    int m() { return 0; }
    static Supplier<Object> s() { return () -> "x"; }
    Supplier<Object> t() { return (Supplier<Object> & java.io.Serializable) () -> this; }
}
class Priv {
    private Priv(int x) { }
    static class In {
        Priv p() { return new Priv(1); }
        Supplier<Object> s() { return (Supplier<Object> & java.io.Serializable) () -> new Priv(2); }
    }
    Supplier<Object> t() { return (Supplier<Object> & java.io.Serializable) () -> this; }
    Supplier<Object> u() { return () -> "a"; }
    private int f;
    static class Q { int g(Priv p) { return p.f; } }
}
