import java.util.*;

class A {
    void m(String s) {}

    private void priv(String s) {}

    void t(Nope x, List<Nope> l, Nope[] a) {
        foo(nope);
        foo(nope, 1);
        m(nope);
        this.bar(nope.x);
        new A().baz(1, nope);
        A.qux(nope);
        new A(nope);
        new Undef2(nope);
        m(nope, 2);
        foo(x);
        foo(l);
        foo(a);
        int y = undefined(1) + foo(nope);
        foo(undefined2(1));
        foo(new Nope());
        foo((Nope) null);
        foo((List<Nope>) null, 1, "a");
        this.<Nope>foo();
        this.<List<Nope>>foo();
        this.<String>gen2(nope);
        foo(String::valueOf, java.util.List::<String>of, ArrayList::new);
    }
}

class C {
    void t() {
        new A().priv(nope);
    }
}
