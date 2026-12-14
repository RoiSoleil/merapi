class Main {
    static final String S = "a";

    static boolean test(Object o) {
        return o != null;
    }

    static Object run() {
        boolean a = "" == null && test(new Object() {});
        boolean b = "" != null && test(new Object() {});
        boolean c = null == "" && test(new Object() {});
        boolean d = null != null && test(new Object() {});
        boolean e = "" == null || test(new Object() {});
        while ("" == null) {
            test(new Object() {});
        }
        return new Object() {};
    }

    void dead(String s, int n, boolean flag) {
        Runnable a = () -> {
            if ("" == null && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable b = () -> {
            if (null == "" && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable c = () -> {
            if ("" != null || !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable d = () -> {
            if (null != null && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable e = () -> {
            if ("" == null) {
                System.out.println(s);
            }
        };
        Runnable f = () -> {
            if ("" != null) {
            } else {
                System.out.println(s);
            }
        };
        Runnable g = () -> System.out.println("" == null ? s : "z");
        Runnable h = () -> System.out.println("" != null ? "z" : s);
        Runnable i = () -> {
            if ("" == null && !s.isEmpty() && n > 0) {
                System.out.println(n);
            }
        };
        Runnable j = () -> {
            Runnable q = () -> {
                if ("" == null) {
                    System.out.println(s);
                }
            };
            q.run();
        };
        Runnable k = () -> {
            if ((flag ? null : null) == "" && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        a.run();
        b.run();
        c.run();
        d.run();
        e.run();
        f.run();
        g.run();
        h.run();
        i.run();
        j.run();
        k.run();
    }

    void live(String s) {
        Runnable a = () -> {
            if ("" != null && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable b = () -> {
            if ("" == null || !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable c = () -> {
            if (null == null && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable d = () -> System.out.println("" != null ? s : "z");
        Runnable e = () -> System.out.println(null != null ? "z" : s);
        Runnable f = () -> {
            if ("" == null) {
                System.out.println("dead");
            }
            System.out.println(s);
        };
        a.run();
        b.run();
        c.run();
        d.run();
        e.run();
        f.run();
    }

    void kept(String s, boolean flag) {
        Runnable a = () -> {
            if (("") == null && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable b = () -> {
            if ("a" + "b" == null && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable c = () -> {
            if (S == null && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable d = () -> {
            if (String.class == null && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable e = () -> {
            if ((String) null == "" && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable f = () -> {
            if (s == null && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        Runnable g = () -> {
            if ((flag ? null : null) == s && !s.isEmpty()) {
                System.out.println(s);
            }
        };
        a.run();
        b.run();
        c.run();
        d.run();
        e.run();
        f.run();
        g.run();
    }

    void guarded(String s) {
        Runnable r = () -> {
            if ("" == null) {
                Object o = new Object() {};
                System.out.println(s);
                System.out.println(o);
            }
        };
        r.run();
    }

    public static void main(String[] args) {
        Main main = new Main();
        main.dead("s", 1, true);
        main.live("s");
        main.kept("s", true);
        main.guarded("s");
        System.out.println(run() != null);
        System.out.println("ok");
    }
}
