public class Main {
    static void m(Number n) {
        System.out.println("m(Number)");
    }

    static <A> void m(A a) {
        System.out.println("m(A)");
    }

    static void k(String s, Object o) {
        System.out.println("k(String, Object)");
    }

    static <T> void k(T t, T u) {
        System.out.println("k(T, T)");
    }

    static <A, B> void z(A a, B b) {
        System.out.println("z(A, B)");
    }

    static void z(Object a, String b) {
        System.out.println("z(Object, String)");
    }

    static void v(Number... n) {
        System.out.println("v(Number...)");
    }

    static <A> void v(A... a) {
        System.out.println("v(A...)");
    }

    Main(Number n) {
        System.out.println("Main(Number)");
    }

    <A> Main(A a) {
        System.out.println("Main(A)");
    }

    interface I {
        default void d(String s) {
            System.out.println("I.d(String)");
        }
    }

    interface J {
        default <U> void d(U u) {
            System.out.println("J.d(U)");
        }
    }

    static class Both implements I, J {
    }

    static <T extends I & J> void bounds(T t) {
        t.<String>d("b");
    }

    static <T extends J & I> void reversed(T t) {
        t.<String>d("b");
    }

    public static void main(String[] args) {
        Main.<Integer>m(1);
        Main.<String>m("b");
        Main.<String>k("b", "c");
        Main.<String, String>z("", "");
        Main.<Integer>v(1);
        new <Integer>Main(1);
        bounds(new Both());
        reversed(new Both());
    }
}
