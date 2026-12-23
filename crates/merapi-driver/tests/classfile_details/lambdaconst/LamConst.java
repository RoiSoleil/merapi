package lambdaconst;

class LamConst {
    interface T { void run() throws Exception; }
    static void t(T t) {}
    static void use(String s) {}
    void m() {
        t(() -> {
            final String f = "x";
            use(f);
            for (final String z : new String[] {"a"}) {
                use(f + z);
            }
        });
        t(() -> {
            final String f = "x";
            use(f);
        });
        final String g = "y";
        use(g);
    }
}
