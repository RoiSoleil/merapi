package deadswitch;

public class DeadSwitch {
    static int f(int a) {
        return a;
    }

    static int never(int n) {
        return n + ((switch (n) { case 0 -> n > 1 && false; default -> false; })
            ? f(switch (n & 3) { case 0: yield 1; case 1: try { yield f(n); } finally { f(2); } default: yield 3; })
            : f(4));
    }

    static int always(int n) {
        return n + ((switch (n) { case 0 -> n > 1 || true; default -> true; })
            ? f(5)
            : f(switch (n) { case 0 -> 1; default -> { try { yield f(n); } finally { f(2); } } }));
    }

    static int n;
    static String str = "a";
    static int vb;

    static Object strings() {
        return (switch (n) { case 0 -> { n++; yield false; } default -> { n++; yield false; } })
            ? switch (str) { case "a" -> 1; default -> vb; }
            : 2;
    }

    static Object plain() {
        return (switch (n) { case 0 -> { n++; yield false; } default -> { n++; yield false; } }) ? 1 : 2;
    }

    static Object live(boolean b) {
        return b ? switch (str) { case "a" -> 1; default -> vb; } : 2;
    }
}
