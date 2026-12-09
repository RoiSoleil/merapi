class K4<E> {
    class B { }
    class A<X> { }
    void m(K4 raw) {
        Object b = raw.new B<>();
        Object c = raw.new B<>() { };
        Object d = raw.new A<>();
    }
}
