package p;

public class B extends A {
    protected static class Prot {
        public static void foo() {}
    }

    public interface I {
        class InI {
            public static void foo() {}
        }
    }

    void m() {
        A.Pkg.foo();
        B.Pkg.foo();
    }
}
