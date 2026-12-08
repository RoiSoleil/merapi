class E {
    static class Base {
        int inherited;
    }

    static class C extends Base {
        Runnable r;
        int x;
        int initialized = 1;
        final int fixed = 2;

        C() {
            this(r = () -> {});
        }

        C(Runnable r) {
            this(this.r = r, 0);
        }

        C(Runnable r, int i) {
            this(C.this.r = r, i, 0);
        }

        C(Runnable r, int i, int j) {
            this((x) = i, "");
        }

        C(int i, String s) {
            this(initialized = i, s, 0);
        }

        C(int i, String s, int j) {
            this(inherited = i, 0L);
        }

        C(int i, long l) {
            super();
        }
    }
}
