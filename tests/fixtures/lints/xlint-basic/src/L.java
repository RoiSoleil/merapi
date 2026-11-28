import java.util.ArrayList;
import java.util.List;
import java.util.function.Supplier;

class L {
    static int counter;
    static final int ZERO = 0;

    static int twice(int x) {
        return x * 2;
    }

    int divisions(int a, long b, char c, double d) {
        int r = a / 0;
        r += a % ZERO;
        long q = b / 0L;
        q %= 0;
        int s = a / '\0';
        double e = d / 0;
        r /= 0;
        int t = a / (1 - 1);
        return r + s + (int) q + (int) e + t;
    }

    void lossy(byte b, short s, int i, long l, float f, double d, Integer boxed) {
        b += 1;
        b += 300;
        b += i;
        s -= l;
        i *= 1.5;
        i += f;
        l += d;
        f += d;
        i += boxed;
        boxed += 1;
        char c = 'a';
        c += 1;
        c += i;
    }

    Object casts(String s, Object o, List<String> list, List<?> wild, int i) {
        String a = (String) s;
        Object b = (Object) o;
        List<String> c = (List<String>) list;
        List<?> d = (List<?>) wild;
        int e = (int) i;
        long f = (long) i;
        Runnable r = (Runnable) () -> { };
        Supplier<String> g = (Supplier<String>) () -> "x";
        String h = (String) "literal";
        Object j = (Object) s;
        return a + b + c + d + e + f + r + g + h + j;
    }

    void empties(boolean flag) {
        if (flag);
        if (flag); else { counter++; }
        if (flag) { }
        while (flag) {
            if (!flag);
            flag = false;
        }
    }

    void statics(L other, Integer boxed) {
        other.counter = 1;
        int x = other.counter;
        other.twice(1);
        this.twice(2);
        boxed.parseInt("3");
        L.twice(3);
        twice(4);
        new L().counter++;
        Object anon = new Object() {
            static int inner;

            void use() {
                this.inner = 1;
            }
        };
    }

    int fallthrough(int k) {
        int r = 0;
        switch (k) {
            case 0:
                r++;
            case 1:
                r++;
                break;
            case 2:
            case 3:
                r--;
            default:
                r = 5;
        }
        switch (k) {
            case 0 -> r++;
            case 1 -> r--;
            default -> { }
        }
        switch (k) {
            case 0:
                if (r > 0) {
                    break;
                }
            case 1:
                return r;
            case 2:
                throw new IllegalStateException();
            case 3:
                r++;
        }
        Runnable run = () -> {
            switch (k) {
                case 0:
                    counter++;
                case 1:
                    counter--;
            }
        };
        return r;
    }

    @SuppressWarnings("fallthrough")
    void suppressedFallthrough(int k) {
        switch (k) {
            case 0:
                counter++;
            case 1:
                counter--;
        }
    }

    @SuppressWarnings({"finally", "divzero", "cast", "static", "empty"})
    int suppressedOthers(boolean flag, L other) {
        if (flag);
        other.counter = 1 / 0;
        Object o = (Object) other;
        try {
            return 1;
        } finally {
            return 2;
        }
    }

    int finallies(boolean flag) {
        try {
            counter++;
        } finally {
            return 1;
        }
    }

    void finallyThrows() {
        try {
            counter++;
        } catch (RuntimeException e) {
            counter--;
        } finally {
            throw new IllegalStateException();
        }
    }

    void finallyLoop() {
        while (true) {
            try {
                counter++;
            } finally {
                break;
            }
        }
        while (true) {
            try {
                counter++;
            } finally {
                continue;
            }
        }
    }
}
