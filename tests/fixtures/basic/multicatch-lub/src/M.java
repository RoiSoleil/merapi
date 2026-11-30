public class M {
    interface Tracing<T extends RuntimeException> {
        T summarize(String s);
    }

    static class A extends IllegalStateException implements Tracing<IllegalStateException> {
        public IllegalStateException summarize(String s) {
            return new IllegalStateException("a" + s);
        }
    }

    static class B extends IllegalArgumentException implements Tracing<IllegalArgumentException> {
        public IllegalArgumentException summarize(String s) {
            return new IllegalArgumentException("b" + s);
        }
    }

    static <T extends Object & Tracing<?>> Object viaVar(T t) {
        return t.summarize("v");
    }

    static void run(int k) {
        try {
            if (k == 0) {
                throw new A();
            }
            throw new B();
        } catch (A | B e) {
            RuntimeException r = e.summarize("x");
            System.out.println(r.getMessage() + " " + e.getMessage() + " " + viaVar(e));
        }
    }

    public static void main(String[] args) {
        run(0);
        run(1);
    }
}
