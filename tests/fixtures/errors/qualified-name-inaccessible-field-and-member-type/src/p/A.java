package p;

public class A {
    private static Object Hidden;

    private static class Hidden {
        public static void foo() {}
    }

    static int Pkg;

    public static class Pkg {
        public static void foo() {}
    }
}
