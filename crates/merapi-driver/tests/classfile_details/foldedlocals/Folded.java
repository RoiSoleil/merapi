package foldedlocals;

public class Folded {
    static boolean c(int k) {
        return k > 1;
    }

    static int and(int n) {
        final boolean t = false && c(n);
        if (t) return 1;
        return t ? 2 : 3;
    }

    static int or(int n) {
        final boolean t = (true || c(n)) || n > 0;
        final boolean u = !(true || c(n));
        return t ? 1 : u ? 2 : 3;
    }

    static boolean constants() {
        final boolean a = false && true;
        final boolean b = a || !(true || false);
        final int i = true ? 3 : 4;
        final String s = "x" + i + (a ? 1 : 2);
        return i > s.length() ? a : b;
    }

    static int parts(int n) {
        final int i = true ? 3 : n;
        final boolean z = "" == null;
        final boolean y = null == null && c(n);
        final boolean x = "a" == "a";
        return i + (z ? 1 : 2) + (y ? 4 : 5) + (x ? 6 : 7);
    }
}
