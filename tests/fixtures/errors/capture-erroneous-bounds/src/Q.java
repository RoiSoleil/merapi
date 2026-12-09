import java.util.*;

public class Q {
    class A { }
    class B extends A { }
    interface I { }
    interface I1 { }
    class E extends B implements I { }
    class F extends B implements I, I1 { }

    class C<W extends B & I1, T extends W> { }
    class D<W extends A, T extends W> { }
    class G<W, T extends List<W>> { }

    C<? extends I, ? extends E> a;
    C<? extends I, ? extends F> b;
    D<?, ? extends B> c;
    D<? extends B, ? extends E> d;
    G<String, ? extends ArrayList<String>> e;
    Map<String, C<? extends I, ? extends E>> f;
    void m(C<?, ? extends E> p) { }
}
