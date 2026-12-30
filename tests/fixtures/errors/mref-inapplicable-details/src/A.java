class MrefDetails {
    interface SAM { MrefDetailsCtor make(int x); }
    SAM s = MrefDetailsCtor::new;
}
class MrefDetailsCtor {
    private MrefDetailsCtor(int x) {}
    MrefDetailsCtor(String s) {}
}
class MrefBounds {
    interface SAM1 { Foo<?> m(String s); }
    interface SAM3 { Foo<?> m(Object o); }
    static class Foo<X extends Number> { Foo(X x) {} }
    static void m1(SAM1 s) {}
    static void m3(SAM3 s) {}
    void test() { m1(Foo::new); m3(Foo::new); }
}
class MrefReturn {
    interface SAM1 { SuperFoo<String> m(); }
    interface SAM3 { SuperFoo<Object> m(); }
    static class SuperFoo<X> {}
    static class Foo<X extends Number> extends SuperFoo<X> {}
    static void m1(SAM1 s) {}
    static void m3(SAM3 s) {}
    void test() { m1(Foo::new); m3(Foo::new); }
}
class MrefGeneric {
    interface F<X> { void m(X x); }
    void m1(Integer i) {}
    <Z> void g(F<Z> f) {}
    void test() { g(this::m1); }
}
