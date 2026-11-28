public class F {
    static class Base {
        int b;
        Base(int x) {}
        int get() { return b; }
    }

    static class Sub extends Base {
        int x;
        int y = 4;
        final int z;

        Sub() {
            int a = x;
            y = 5;
            this.x = 1;
            z = 2;
            int c = get();
            super(this.x);
        }

        Sub(int q) {
            b = 3;
            this(q, q);
        }

        Sub(int q, int r) {
            z = q;
            super(r);
        }
    }
}
