class VR {
    static abstract value class Base {
        final int b;
        Base() { b = 1; }
        int m() { return b; }
    }
    static value class A extends Base {
        final int x;
        A(int x) {
            this.x = x;
            int y = m();
            Object o = this;
            int z = b;
            if (x < 0) return;
        }
        int n() { return x; }
    }
    record R(int x) {
        R(int x) {
            this.x = x;
            System.out.println(this);
            int k = n();
        }
        int n() { return 1; }
    }
}
