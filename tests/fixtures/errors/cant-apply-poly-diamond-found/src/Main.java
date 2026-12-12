public class Main {
    static class Box<T> { Box(T t) {} }
    static <T> void sink(int n, T t) {}
    void test() { sink(new Box<>("s"), "x"); }
}
