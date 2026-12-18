package pool.supermethod.p;

public class Base {
    protected int pf = 5;
    protected long pl = 6L;

    protected static int sm(int x) {
        return x + 2;
    }

    protected static int smi(Integer x) {
        return x + 2;
    }

    public static int pub(int x) {
        return x + 3;
    }

    static int pkg(int x) {
        return x + 4;
    }

    protected static String tag(String a, int b) {
        return a + b;
    }

    protected static <T> T id(T t) {
        return t;
    }

    protected static void sink(Integer x) {
        System.out.print("S" + x);
    }
}
