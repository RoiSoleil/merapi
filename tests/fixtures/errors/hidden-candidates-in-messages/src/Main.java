package a;

import java.math.BigInteger;

class Base {
    Base() { }

    static class Copier {
        static Copier copy(String s) { return null; }
        static Copier copy(int[] s, int n) { return null; }
    }
}

class Main {
    static class Own extends BigInteger {
        Own(Main m) { super(m); }
    }

    void m(StringBuilder b, Base.Copier c) {
        b.append();
        b.append(1, 2);
        c.clone(1);
        c.finalize("x", 2);
        Base.Copier.clone();
        "x".value(1);
        new a.b.Prot();
        new a.b.Prot("x");
    }
}
