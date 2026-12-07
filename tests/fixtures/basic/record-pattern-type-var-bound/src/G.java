public class G {
    sealed interface I<T> {}
    record Box<V>(V v) implements I<V> {}

    static <B extends CharSequence & Runnable, Z extends I<B>> int both(Z b) {
        return b instanceof Box(var s) ? s == null ? 1 : s.length() : -1;
    }

    static <B extends CharSequence, Z extends I<B>> int single(Z b) {
        return b instanceof Box(var s) ? s.length() : -1;
    }

    static <B extends CharSequence, Y extends I<B>, Z extends Y> int chained(Z b) {
        return switch (b) {
            case Box(var s) -> s.length();
        };
    }

    public static void main(String[] args) {
        System.out.println(both(new Box<>(null)) + " " + single(new Box<>("abc")) + " "
                + chained(new Box<>("hello")));
    }
}
