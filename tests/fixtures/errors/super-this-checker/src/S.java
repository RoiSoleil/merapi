class S {
    int f = 1;

    S() {
        super();
        super();
    }

    S(int x) {
        {
            this();
        }
    }

    S(long x) {
        if (x > 0) {
            return;
        }
        this();
    }

    S(String s) {
        Runnable r = () -> {
            super();
        };
        this();
    }

    void m() {
        this(1);
        new Object() {
            void n() {
                super();
            }
        };
    }

    static int g(int x) {
        return x;
    }

    S(char c) {
        this(g(c) > 0 ? 1 : 2);
        this(3);
        int y = f;
    }
}
