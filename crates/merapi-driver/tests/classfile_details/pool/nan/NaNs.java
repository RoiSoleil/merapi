package pool.nan;

class NaNs {
    static double a() { return 0.0 / 0.0; }
    static double b() { return Double.NaN; }
    static float c() { return 0.0f / 0.0f; }
    static double d() { return 0.0 * Double.POSITIVE_INFINITY; }
    static double e() { return Double.POSITIVE_INFINITY - Double.POSITIVE_INFINITY; }
    static double f() { return 5.0 % 0.0; }
    static double g() { return -(0.0 / 0.0); }
    static float h() { return (float) (0.0 / 0.0); }
    static double i() { return 0.0f / 0.0f; }
}
