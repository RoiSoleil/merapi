package q;

import p.A;

class C<T extends A & C.I, U extends A & C.J, V extends A & C.K<String>> {
    interface I { void m(); }
    interface J { void n(); }
    interface K<X> { void o(); default void o(X x) { } }
    interface L { void o(); }
    <W extends A & L> void w() { }
    void use(Object x) {
        Object a = (A & I) x;
        Object b = (A & L) x;
    }
}
