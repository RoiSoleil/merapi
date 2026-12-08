public class Main {
    class Inner {
        static final int K = 1;
        static final String S = "s" + K;
        static final Object O = null;
        static int counter, other = 2;
        static void m() {}
        static {
        }
        static class Nested {}
        interface Marker {}
        @interface Note {}
        enum Color { RED }
    }

    static class StaticNested {
        static int fine;
        class Deeper {
            static int notFine;
        }
    }

    interface Holder {
        class Implicit {
            static int fine;
        }
    }

    void local() {
        class Local {
            static final int K = 3;
            static int bad;
        }
        Object o = new Object() {
            static final int K = 4;
            static void bad() {}
        };
    }

    enum E {
        A {
            static int bad;
        };
    }
}
