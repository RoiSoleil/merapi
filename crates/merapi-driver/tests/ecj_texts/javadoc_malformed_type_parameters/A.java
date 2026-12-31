/**
 * @param <T> first
 * @param <V> second
 * @param <U> third
 */
class X<T, , V> {
}
class Y {
    /**
     * @param <T> first
     * @param <V> second
     * @param <U> third
     */
    <T, , V> void m(int val) {
    }
}
class Z {
    /**
     * @param <T> first
     * @param <V> second
     * @param <U> third
     */
    <T, , V> Z(int val) {
    }
}
