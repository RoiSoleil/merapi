import java.util.function.Supplier;

public class C {
    record R(String s, Object o) {
        public String s() {
            if (o instanceof Supplier<?> sup) {
                sup.get();
            }
            return s;
        }
    }

    static R ok(String s) {
        return new R(s, null);
    }

    static R bad() {
        return new R("x", (Supplier<String>) () -> { throw new IllegalStateException("boom"); });
    }

    final String v;

    C(String a, String b) {
        v = a + "/" + b;
    }

    C(R o1, R o2, R o3) {
        String val1 = o1 instanceof R(String s, _) ? s : null;
        this(val1, o2 instanceof R(String s, _) ? s : null);
        String val2 = o3 instanceof R(String s, _) ? s : null;
        System.out.println("after " + val2);
    }

    static void run(String label, Supplier<C> c) {
        try {
            System.out.println(label + " " + c.get().v);
        } catch (MatchException e) {
            System.out.println(label + " " + e.getClass().getName() + " " + e.getCause().getMessage());
        }
    }

    public static void main(String[] args) {
        run("ok", () -> new C(ok("a"), ok("b"), ok("c")));
        run("pre", () -> new C(bad(), ok("b"), ok("c")));
        run("nest", () -> new C(ok("a"), bad(), ok("c")));
        run("post", () -> new C(ok("a"), ok("b"), bad()));
    }
}
