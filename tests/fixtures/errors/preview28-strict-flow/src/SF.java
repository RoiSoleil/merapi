class SF {
    static value class A {
        int x;
        int y;
        A(int v) {
            x = v;
            super();
            y = 2;
        }
        A() {
            x = 1;
        }
        A(long v) {
            if (v > 0) {
                x = 1;
                y = 2;
            }
        }
        A(String s) {
            this();
        }
    }
    static value class B {
        int x;
    }
    static value class C {
        final int x;
        C(boolean b) {
            if (b) x = 1;
        }
    }
    record R(int a, int b) {
        R(int a, int b) {
            this.a = a;
        }
    }
    record Q(int a) {
        Q {
        }
    }
}
