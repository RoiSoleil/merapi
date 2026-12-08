public class EP {
    record R(String s, Object o) {
        public String s() {
            if (o instanceof RuntimeException e) {
                throw e;
            }
            return s;
        }
    }

    static value class V {
        String a;
        int n;
        V(Object o) {
            a = o instanceof R(String s, Object x) ? s : "none";
            n = a.length();
            super();
            String b = o instanceof R(String s, Object x) ? s + n : a;
            System.out.println(a + " " + b);
        }
    }

    static void run(Object o) {
        try {
            System.out.println(new V(o).n);
        } catch (MatchException e) {
            System.out.println("match " + e.getCause().getMessage());
        }
    }

    public static void main(String[] args) {
        run(new R("abc", null));
        run("plain");
        run(new R("x", new IllegalStateException("boom")));
    }
}
