import java.util.function.*;

class E {
    static class Sup { int s; }
    static class C extends Sup {
        int a;
        int b = 1;
        final int c = 2;
        final int d;
        int e;
        C() {
            a = 1;
            b = 2;
            c = 3;
            d = 4;
            s = 5;
            int r1 = s;
            int r2 = b;
            int r3 = c;
            int r4 = a;
            Runnable q = () -> { int z = a; };
            IntSupplier q2 = () -> e;
            Runnable q3 = () -> { e = 1; };
            Object o = new Object() { int g = a; };
            super();
        }
        C(int x) {
            this();
            int r = a;
        }
        C(long x) {
            int r = a;
            this();
        }
    }
    static value class V {
        int a;
        int b = 1;
        V() {
            a = 1;
            b = 2;
            int r2 = b;
            Runnable q = () -> { int z = a; };
            Object o = new Object() { int g = a; };
        }
        V(long x) {
            int r = a;
            this();
        }
    }
}
