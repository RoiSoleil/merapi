class F {
    static abstract value class B {
        int b = 1;
        int m() { return 1; }
    }
    static value class V extends B {
        int a = 2;
        int c = a + 1;
        int d = b;
        int e = m();
        Object f = this;
        int g = this.a;
        int h = V.this.a;
        Runnable r = () -> System.out.println(a);
        Object o = new Object() { int k = a; };
        int i = super.m();
    }
    record R(int x) {
        static int s = 0;
        R {
            int y = s;
            if (x < 0) return;
        }
    }
}
