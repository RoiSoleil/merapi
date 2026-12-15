class F2 {
    Object o = new Object() {
        class In<T> { <U> void f(T t, U u) { String s = t; String v = u; } }
        <W> void g(W w) { int i = w; }
    };
}
