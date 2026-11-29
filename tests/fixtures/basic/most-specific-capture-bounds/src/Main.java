public class Main {
    static class W<T> {
        String m(T t) {
            return "m(T)";
        }

        String m(Number n) {
            return "m(Number)";
        }

        String s(T t) {
            return "s(T)";
        }

        String s(String s) {
            return "s(String)";
        }
    }

    static String superInteger(W<? super Integer> w) {
        return w.m(1);
    }

    static String unbounded(W<?> w) {
        return w.s(null);
    }

    static String extendsInteger(W<? extends Integer> w) {
        return w.m(null);
    }

    static String exact(W<Integer> w) {
        return w.m(1);
    }

    public static void main(String[] args) {
        W<Integer> w = new W<>();
        System.out.println(superInteger(w));
        System.out.println(unbounded(w));
        System.out.println(extendsInteger(w));
        System.out.println(exact(w));
    }
}
