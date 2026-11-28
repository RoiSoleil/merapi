public class P {
    void n() throws String { }
    void use() { n(); }
    interface J { default String k() { return null; } }
    record S(Object k) implements J {
        public Object k() { return k; }
    }
}
class Q {
    void z(P p) { p.n(); }
    static abstract class A<T> { abstract T get(); }
}
