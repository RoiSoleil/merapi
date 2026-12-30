class MrefCtorKinds {
    interface ClassFactory { Object m(); }
    interface ArrayFactory { Object m(int i); }
    @interface Anno {}
    enum E {}
    interface I {}
    static class Foo<X> {}
    void m(ClassFactory cf) {}
    void m(ArrayFactory af) {}
    void test() {
        ClassFactory c1 = Anno::new;
        ClassFactory c2 = E::new;
        ClassFactory c3 = I::new;
        ClassFactory c4 = Foo<?>::new;
        ClassFactory c5 = 1::new;
        ArrayFactory a1 = Foo<?>[]::new;
        ArrayFactory a2 = Foo<? extends String>[]::new;
        m(Anno::new); m(E::new); m(I::new); m(Foo<?>::new); m(1::new);
        m(Foo<?>[]::new); m(Foo<? extends String>[]::new);
    }
}
class MrefRawCtor {
    static class Foo<X> {}
    interface Supplier<X> { X make(); }
    interface ExtSupplier<X> extends Supplier<X> {}
    void m1(Supplier<Foo<String>> s) {}
    void m2(Supplier<Foo<String>> s) {}
    void m2(ExtSupplier<Foo<Integer>> s) {}
    void test() {
        Supplier<Foo<String>> s = Foo::<Number>new;
        m1(Foo::<Number>new);
        m2(Foo::<Number>new);
    }
}
class MrefArrayCtor {
    interface ArrayFactory<X> { X make(int size); }
    interface Bad1<X> { X make(); }
    interface Bad2<X> { X make(int a, int b); }
    interface Bad3<X> { X make(String s); }
    void test() {
        Bad1<int[]> f1 = int[]::new;
        Bad2<int[]> f2 = int[]::new;
        Bad3<int[]> f3 = int[]::new;
        ArrayFactory<Integer> f4 = int[]::new;
        ArrayFactory<Integer[]> f5 = int[]::new;
    }
}
class MrefPrimitive {
    interface SAM<T> { T m(T s); }
    static <T> SAM<T> infmethod(SAM<T> t) { return t; }
    void test() {
        SAM<Object> s = infmethod(int::new);
        s.m();
    }
}
