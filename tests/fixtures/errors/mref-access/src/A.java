class MrefAccess {
    interface Function<X, Y> { Y m(X x); }
    <T> void test(T t) {
        Function<T, Object> f = T::clone;
    }
    interface F { MrefAccess.NAFI m(); }
    interface NAFI {
        private void foo() {}
    }
    void own() { F f = NAFI::foo; }
}
class MrefAccessOther {
    void test() {
        MrefAccess.F f = MrefAccess.NAFI::foo;
    }
}
class MrefHidden {
    private static class Foo { static int j(int i) { return i; } }
    static Foo foo = new Foo();
    interface IntSam { int m(int i); }
    IntSam s = MrefHidden.foo::j;
}
class MrefBound {
    interface Function<X, Y> { Y m(X x); }
    interface BiFunction<X, Y, Z> { Z m(X x, Y y); }
    Object m(int i) { return null; }
    static Object m(String t) { return null; }
    Object m2(int i) { return null; }
    static Object m2(long t) { return null; }
    void test() {
        Function<MrefBound, Object> f1 = MrefBound::m;
        BiFunction<MrefBound, String, Object> f2 = MrefBound::m2;
    }
}
