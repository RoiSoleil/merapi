package p;

public class A {
    public A() {
        m();
    }

    void m() {
    }

    final class F {
        F() {
            m();
        }
    }

    public static class N {
        public N() {
            x();
        }

        void x() {
        }
    }

    public static final class Fin {
        public Fin() {
            hashCode();
        }
    }

    static class Hidden {
        public Hidden() {
            toString();
        }
    }
}
