package util;

public final class MathUtil {
    private MathUtil() {}
    public static int square(int x) { return x * x; }
    public static int cube(int x) { return x * square(x); }
}
