class H {
    class B { }
    interface I { }
    interface I1 { }
    class E extends B implements I { }
    class G<X, W extends B & I1, T extends W> { }
    class G2<X extends B, W extends B & I, T extends W> { }
    G<Missing, ? extends I, ? extends E> a;
    G2<? extends Missing, ? extends I, ? extends E> b;
}
