class Main {
    class A { class Main { } }
    class B { class B { } }
    interface I { interface I { } }
    enum E { X; enum E { Y } }
    record R() { record R() { } }
    @interface N { @interface N { } }
}

class Methods<T> {
    Methods(int i, String s) { class A { class A { } } }
    static { class B { class B { } } }
    { class D { class D { } } }
    void m() { class Methods { } }
    <Q> void m(T t, java.util.List<Q>... q) { class A { class A { } } }
    class C { void n() { class C { } } }
    Object o = new Object() { class Methods { } };
    void valid() { class F { } }
    void valid(int i) { class F { } class G { void n() { Object H = null; } } }
}
