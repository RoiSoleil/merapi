class Main<X> {
    interface V {
        void m(Object o);
    }

    interface SAM {
        int m();
    }

    static abstract class Sup {
        abstract int foo();
    }

    static abstract class Sub extends Sup {
        abstract int foo();

        void test() {
            SAM s = super::foo;
        }
    }

    V v = Main<String>::m;

    void test() {
        g(Main<String>::m);
    }

    void g(V v) {}

    static void m(Object o) {}
}
