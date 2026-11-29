public class Main {
    static void attempt(String what, Runnable r) {
        try {
            r.run();
            System.out.println(what + " passed");
        } catch (AssertionError e) {
            System.out.println(what + " failed: " + e.getMessage());
        }
    }

    public static void main(String[] args) {
        Main.class.getClassLoader().setClassAssertionStatus("A", true);
        attempt("N", () -> new A.N().f(-1));
        attempt("I", () -> new A.I() {}.g(-1));
        attempt("J.C", () -> A.J.C.accept(1));
        attempt("J.k", () -> A.J.k(2));
        System.out.println(A.I.h(A.E.X));
    }
}
