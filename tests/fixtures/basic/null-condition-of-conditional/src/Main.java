class Main {
    static final boolean T = true;
    static final boolean F = false;

    static void p(Object o) {
        System.out.println(o instanceof Integer ? o : "object");
    }

    static void variable(String s) {
        if ((T ? "a" : s) == null) p(new Object() { }); else p(1);
        if ((T ? "a" : s) != null) p(2); else p(new Object() { });
        if (null == (F ? s : "a")) p(new Object() { }); else p(3);
        if ((T ? (T ? "a" : "b") : s) == null) p(new Object() { }); else p(4);
        if ((T ? ("a") : s) == null) p(new Object() { }); else p(5);
        if ((T ? "a" : new Object() { }.toString()) == null) p(new Object() { }); else p(6);
        p((T ? "a" : s) == null ? 7 : 8);
        p((T ? (T ? "a" : s) : s) != null ? 9 : 10);
        p(("a" == null ? "b" : "c") == null ? 11 : 12);
        Runnable r = () -> p((T ? "b" : s) != null ? 13 : 14);
        r.run();
    }

    static void constant() {
        if ((T ? "a" : "b") == null) p(new Object() { }); else p(15);
        if ((T ? (F ? "a" : "b") : "c") != null) p(16); else p(new Object() { });
        p((T ? "a" : "b") == null ? 17 : 18);
        p(null != ((F ? "a" : "b")) ? 19 : 20);
        p((String) (T ? "a" : "b") == null ? 21 : 22);
        p((T ? (String) "a" : "b") == null ? 23 : 24);
    }

    static void nulls(String s) {
        if ((T ? null : s) == null) p(25); else p(new Object() { });
        if ((T ? null : s) != null) p(new Object() { }); else p(26);
        if ((T ? (T ? null : s) : s) != null) p(new Object() { }); else p(27);
        p((T ? null : s) == "a" ? 28 : 29);
        p((T ? null : s) == (T ? "a" : s) ? 30 : 31);
        p((T ? null : s) == (T ? "a" : "b") ? 32 : 33);
        p((T ? null : new Object() { }) == null ? 34 : 35);
        p((T ? (String) null : s) == null ? 36 : 37);
    }

    public static void main(String[] args) {
        variable("s");
        constant();
        nulls("s");
    }
}
