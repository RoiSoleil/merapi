public class T {
    private final String store;
    private final Runnable work = () -> {
        final String s = T.this.store;
        System.out.println("store " + s);
    };
    private final java.util.function.Supplier<String> other = () -> T.this.store + "!";

    T(String store) {
        this.store = store;
    }

    public static void main(String[] args) {
        T t = new T("x");
        t.work.run();
        System.out.println(t.other.get());
    }
}
