class A {
    int f() { return 0; }
    void m(int x) {
        f() = x + undefined;
        (x + 1) = 2;
        f()++;
        --m(1);
        this = null;
        A.class = null;
        f() += 1;
    }
}
