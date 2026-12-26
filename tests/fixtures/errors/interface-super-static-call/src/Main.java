interface I {
    static void m() {
    }

    default void d() {
    }
}

class Main implements I {
    void n() {
        I.super.d();
        I.super.m();
    }
}
