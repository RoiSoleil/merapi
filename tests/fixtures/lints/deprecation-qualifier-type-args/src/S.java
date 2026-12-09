import java.util.List;

class Sup<T> {
    class I {
        class J { }
    }
}

class Sub<X> extends Sup<Dep> { }

class Sup2<T extends Number> {
    class I { }
}

class Sub2<A, B extends Number> extends Sup2<B> { }

class S {
    Sub<String>.I f;
    Sub2<String, Integer>.I f2;
    Sup<DA>.I.J f3;
    Sub<List<DA>>.I.J f4;
    void m(Sub<String>.I p) {
        Sub<String>.I g = null;
        Sub2<String, Integer>.I g2 = null;
        Sup<DA>.I.J g3 = null;
        Sub<List<DA>>.I.J g4 = null;
    }
}
