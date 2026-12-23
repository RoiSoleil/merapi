package returnline;

import java.util.ArrayList;

public class Return {
    static class Fields {
        Object a = new Object();
        static final int K = 3;
        @Deprecated
        private Object b =
            new Object();

        void m() {
        }
    }

    static class Constants {
        final int a = 1;
        final String s = "s";
        static final String T = "t";
        int unset;
    }

    static class Block {
        Object a = new Object();
        {
            a.hashCode();
        }
    }

    static class Static {
        Object a = new Object();
        static
            Object z = new Object();
        static {
            z.hashCode();
        }
    }

    static class Several {
        int a = 1,
            b = 2;
    }

    static class Asserted {
        int unset;
        {
            assert unset == 0;
        }
    }

    enum Kind {
        A, B {
            int c = 4;
        };

        int d = ordinal();
    }

    class Inner {
        Object outer = Return.this;
    }

    static class Declared {
        int a = 5;

        Declared() {
        }
    }

    Object anonymous(int captured) {
        return new Object() {
            int q = captured;

            public String toString() {
                return "" + q;
            }
        };
    }

    static Object list() {
        class Local {
            Object l = new Object();
        }
        return new ArrayList<Object>() {
            Object field = new Local();
            {
                add(field);
            }
        };
    }
}
