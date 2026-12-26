class A {
    static int s;
    int f;
    int g;
    volatile int v;

    A(int f) {
        f = f;
        this.f = f;
    }

    void fields(A a) {
        f = f;
        this.f = f;
        f = this.f;
        this.f = this.f;
        (f) = (f);
        f = g;
        a.g = a.g;
        a.g = g;
        g = a.g;
        A.this.g = g;
        v = v;
    }

    void statics() {
        s = s;
        A.s = s;
        s = A.s;
    }

    void locals(int p) {
        p = p;
        int x = 1;
        x = x = 2;
        x = ++x;
        x = x++;
        x = x + 0;
        x = p;
        for (int i = 0; i < x; i = i) {
        }
        Runnable r = () -> {
            f = f;
        };
        r.run();
    }

    void nested() {
        new Object() {
            void q() {
                f = f;
            }
        }.q();
    }

    @SuppressWarnings("all")
    void quiet(int p) {
        p = p;
    }
}
