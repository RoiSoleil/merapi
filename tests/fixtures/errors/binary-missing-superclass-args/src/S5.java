class S5 {
    void use(Runnable r) {}

    void a(pd.E4 c) {
        use(c::foo);
        Runnable r = c::foo;
        Object o = (Runnable) c::foo;
    }
}
