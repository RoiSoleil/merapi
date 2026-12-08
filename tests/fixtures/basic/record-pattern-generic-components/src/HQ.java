public class HQ {
    record B<T>(T t) {}
    static <U extends Number> String f(B<U> b) {
        return b instanceof B<U>(U u) ? "match " + u : "no";
    }
    static String g(B<? extends CharSequence> b) {
        return b instanceof B<? extends CharSequence>(CharSequence c) ? "match " + c : "no";
    }
    @SuppressWarnings("unchecked")
    public static void main(String[] args) {
        System.out.println(f(new B<>(1)) + " " + f(new B<>(null)) + " " + g(new B<>(null)));
        B<Integer> bad = (B<Integer>) (B<?>) new B<>("x");
        try {
            System.out.println(f(bad));
        } catch (ClassCastException e) {
            System.out.println("cce");
        }
    }
}
