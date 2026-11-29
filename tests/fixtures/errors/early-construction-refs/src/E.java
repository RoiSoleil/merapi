public class E {
    String n = "e";

    E() {
    }

    E(Object o) {
    }

    class A {
        int f = 1;

        A() {
            class L {
                L() {
                    class M {
                        int g() {
                            return f;
                        }
                    }
                    super();
                }
            }
            super();
        }
    }

    class Inner extends E {
        Inner() {
            super(new Object() {
                public String toString() {
                    return n;
                }
            });
        }
    }

    static class S {
        int v;

        S() {
            this(new Object() {
                int w = v;
            });
        }

        S(Object o) {
        }
    }
}
