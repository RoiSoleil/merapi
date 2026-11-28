public class O {
    abstract class In<T> { abstract T get(); }
    void s() {
        In<String> a = new In<>() { String get() { return "a"; } };
        In<String> b = new In<String>() { String get() { return "b"; } };
    }
    interface I { String m(); }
    record R(String m) implements I {
        public String m() throws Exception { return m; }
    }
    interface J { default Object k() { return null; } }
    record S(Object k) implements J {
        public Object k() { return k; }
    }
    void n() throws String { }
    void use() { n(); }
    static abstract class A<T> { abstract T get(); }
    void st() {
        A<String> x = new A<>() { String get() { return ""; } static void helper() { } };
    }
}
