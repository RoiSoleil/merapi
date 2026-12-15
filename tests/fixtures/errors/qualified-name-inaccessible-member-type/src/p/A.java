package p;

public class A {
    private static class Hidden {
        public Hidden() {}
        public static void foo() {}
        public void bar() {}
    }

    static class Pkg {
        public Pkg() {}
        public static void foo() {}
    }

    public static Object h() {
        return null;
    }
}
