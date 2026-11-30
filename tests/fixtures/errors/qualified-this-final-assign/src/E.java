public class E {
    private final String store;
    private final Runnable simple = () -> System.out.println(store);
    private final Runnable dotted = () -> System.out.println(this.store);
    private final String early = E.this.store;

    E(String store) {
        E.this.store = store;
    }
}
