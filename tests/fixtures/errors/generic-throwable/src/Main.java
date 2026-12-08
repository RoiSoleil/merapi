public class Main<T> {
    class Problem extends Exception {}

    static class Failure<U> extends RuntimeException {}

    void m() {
        class Local<V> extends Error {}
    }
}
