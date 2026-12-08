class W<A extends W.K & W.P> {
    interface P { default Object clone() { return null; } }
    interface K { void m(); }
    interface Q { default void finalize() { } }
    static class Base { }
    static class Pub { public Object clone() { return null; } }
    <B extends Base & P> void a() { int x = "s"; }
    <C extends Pub & P> void b() { }
    <D extends K & Q & P> void c() { }
    <E extends Runnable> void d() { }
    void e(Object o) {
        Runnable r = (Runnable & Q) () -> {};
        Object s = (Pub & P) o;
    }
}
