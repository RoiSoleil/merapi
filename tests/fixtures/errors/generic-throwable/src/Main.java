public class Main<T> {
    class Problem extends Exception {}

    Object o = new Exception() {};

    static Object p = new Exception() {};

    static class Failure<U> extends RuntimeException {}

    void m() {
        class Local<V> extends Error {}
    }
}
