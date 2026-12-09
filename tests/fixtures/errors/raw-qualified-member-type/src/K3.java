class K3<E> {
    class A<X> { }
    class B { }
    void m(K3 raw, K3<String> ok) {
        Object b = raw.new A<String>();
        Object c = raw.new A<String>() { };
        Object d = ok.new A<String>();
        Object e = raw.new B();
        Object f = raw.new A();
        Object g = raw.new A<>();
    }
}
