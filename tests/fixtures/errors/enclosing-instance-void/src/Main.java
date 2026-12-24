class Main {
    class Inner {
        int x;
    }

    static void v() {}
    void w() {}
    Main self() { return this; }
    static void use(Object o) {}

    void m() {
        Object o = v().new Inner();
        v().new Inner();
        use((v()).new Inner());
        int x = v().new Inner().x;
        o = this.w().new Inner(y);
        o = self().w().new Missing();
        o = v().new Inner() { int q = z; };
        Runnable r = () -> v().new Inner();
    }

    Object n() {
        return ((self().w())).new Inner();
    }
}
