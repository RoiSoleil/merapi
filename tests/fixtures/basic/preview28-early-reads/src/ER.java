public class ER {
    static value class A {
        int x;
        int y = 3;
        int z = y + 1;
        A(int v) {
            x = v;
            int t = x + y;
            System.out.println(t + " " + z);
        }
        A() {
            x = 7;
            super();
            System.out.println(x);
        }
    }

    static abstract value class B {
        final int b;
        B(int b) { this.b = b; }
    }

    static value class C extends B {
        int c;
        long d;
        C(int v) {
            c = v;
            d = c + 1L;
            super(c * 2);
        }
    }

    static value class D {
        long a;
        String s;
        D(long b, String s) {
            this.a = b;
            this.s = s + a;
            if (a > 2) {
                System.out.println(a + s.length());
            }
        }
    }

    static class N {
        int x;
        String s;
        final int f;
        int h = 4;
        boolean ok;
        N(int v) {
            x = v;
            f = x + 1;
            int y = x + f;
            s = "a" + y + ok;
            x++;
            super();
            System.out.println(x + " " + y + " " + s + " " + f + " " + h);
        }
    }

    public static void main(String[] args) {
        new A(4);
        new A();
        C c = new C(5);
        System.out.println(c.b + " " + c.c + " " + c.d);
        System.out.println(new D(3L, "x").s);
        new N(3);
    }
}
