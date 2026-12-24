public class Main {
    record Pair(Object a, Object b) {
    }

    static Object next(int n) {
        return n;
    }

    static int conditional(int n) {
        int s = 0;
        int last;
        do {
            last = s;
            final int v = next(n) instanceof Integer p && p > 1 ? p : 4;
            s += v;
        } while ((next(s) instanceof Integer q && q > 7 ? q : n) < 3);
        return s;
    }

    static int record(int n) {
        int s = 0;
        int last;
        do {
            last = s;
            final int v = next(n) instanceof Pair(Integer a, Integer b) && a > b ? a : 5;
            final int w;
            w = v;
            s += w;
        } while (next(s) instanceof Integer q && q < 9);
        return s;
    }

    static int switched(int n) {
        int s = 0;
        int last;
        for (int i = 0; next(i) instanceof Integer q && q < 3; i++) {
            last = s;
            final int v = switch (next(n)) {
                case Integer p when p > 2 -> p;
                case Pair(var a, var b) -> 1;
                default -> 2;
            };
            s += v;
        }
        return s;
    }

    static int nested(int n) {
        int s = 0;
        int last;
        while (next(s) instanceof Integer q && q < 9) {
            do {
                last = s;
                final int v = !(next(n) instanceof Integer p) ? 1 : p;
                s += v;
            } while (next(s) instanceof Integer r && r < 4);
        }
        return s;
    }

    public static void main(String[] args) {
        System.out.println(conditional(3) + " " + record(1) + " " + switched(5) + " " + nested(2));
    }
}
