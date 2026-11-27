public class Main {
    static String f(int x) { return "int"; }
    static String f(long x) { return "long"; }
    static String f(double x) { return "double"; }
    static String f(Object x) { return "Object"; }
    static String f(String x) { return "String"; }
    static String f(Integer x) { return "Integer"; }
    static String g(long x) { return "g-long"; }
    static String g(Integer x) { return "g-Integer"; }
    static String h(Object o) { return "h-Object"; }
    static String h(int... xs) { return "h-varargs" + xs.length; }
    static String v(String fmt, Object... args) { return fmt + args.length; }
    static int total(int... xs) {
        int t = 0;
        for (int x : xs) t += x;
        return t;
    }
    static String w(char c) { return "char"; }
    static String w(int i) { return "int"; }
    public static void main(String[] args) {
        byte b = 1;
        short s = 2;
        char c = 'c';
        System.out.println(f(b) + f(s) + f(c) + f(1) + f(1L) + f(1f) + f(1.0));
        System.out.println(f("s") + f(new Object()) + f(Integer.valueOf(3)));
        System.out.println(g(5));
        System.out.println(h(5));
        System.out.println(h());
        System.out.println(h(1, 2));
        System.out.println(v("x"));
        System.out.println(v("x", 1, "two", 3.0));
        System.out.println(total() + total(1) + total(1, 2, 3));
        System.out.println(total(new int[] {4, 5}));
        System.out.println(w('x') + w(120) + w(c));
        System.out.println(Math.max(3, 7L));
        System.out.println(Math.max(2.5f, 1));
        System.out.println(Math.abs(-4));
        System.out.println(Math.abs(-4.5));
        System.out.println(Integer.toString(255, 16));
        System.out.println(Integer.parseInt("123") + 1);
        Object o = "str";
        System.out.println(f(o));
        System.out.println(String.valueOf('q'));
        System.out.println(String.valueOf(12));
        System.out.println(String.valueOf(true));
    }
}
