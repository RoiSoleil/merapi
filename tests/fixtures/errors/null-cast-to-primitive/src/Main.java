public class Main {
    static int literal() {
        return (int) null;
    }

    static double parenthesized() {
        return (double) (null);
    }

    static int conditional(boolean p) {
        return (int) (p ? null : null);
    }

    static long switchExpression(int n) {
        return (long) switch (n) {
            case 0 -> null;
            default -> null;
        };
    }

    static Integer boxed() {
        return (Integer) null;
    }
}
