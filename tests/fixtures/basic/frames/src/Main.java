class Base {
    final String tag;
    Base(String tag) { this.tag = tag; }
}

class Child extends Base {
    final long id;
    Child(int x, boolean b) {
        super(b ? "yes" + x : x > 5 ? "big" : null);
        long t = x;
        if (b) {
            t *= 2;
        }
        this.id = t;
    }
    Child(boolean flag) {
        this(flag ? 1 : 2, !flag && true);
    }
}

public class Main {
    static String pick(int a, Object o) {
        return a > 0 ? (o == null ? "null" : o.toString()) : "neg";
    }
    static int nested(int n) {
        int result = 0;
        outer:
        for (int i = 0; i < n; i++) {
            long acc = i;
            double scale = 1.5;
            int j = 0;
            do {
                if (j % 2 == 0 || j == 3 && i > 1) {
                    acc += j;
                    continue;
                }
                if (acc > 20) continue outer;
                if (acc < -1) break outer;
            } while (++j < 5 || (j < 7 && i == 0));
            boolean big = acc > 10;
            result += big ? (int) (acc * scale) : (int) acc;
        }
        return result;
    }
    static StringBuilder sb(Object o) {
        return new StringBuilder(o == null ? "none" : o.toString());
    }
    public static void main(String[] args) {
        System.out.println(pick(1, null) + pick(2, 7) + pick(-1, "x"));
        System.out.println(nested(6));
        Child c = new Child(7, true);
        System.out.println(c.tag + " " + c.id);
        Child d = new Child(false);
        System.out.println(d.tag + " " + d.id);
        System.out.println(new Child(3, false).tag);
        System.out.println(sb(args.length > 0 ? args[0] : null).append(args.length == 0));
        int x;
        boolean flag = args.length == 0;
        if (flag) x = 1; else x = 2;
        System.out.println(x);
        long w;
        while (true) {
            w = 42L;
            if (flag) break;
        }
        System.out.println(w);
        String s = flag ? null : "nonnull";
        System.out.println(s == null ? "is null" : s);
        System.out.println(Math.max(flag ? 1 : 2, args.length > 3 ? 4 : 3));
        Object o = flag ? (Object) "str" : (Object) Integer.valueOf(1);
        System.out.println(o);
        double dd = flag ? 1 : 2.0;
        float ff = flag ? 1f : 2;
        System.out.println(dd + ff);
        boolean both = flag && x == 1;
        boolean either = !flag || x == 2;
        System.out.println(both + " " + either);
        int[] arr = flag ? new int[] {1, 2} : null;
        System.out.println(arr != null ? arr.length : -1);
    }
}
