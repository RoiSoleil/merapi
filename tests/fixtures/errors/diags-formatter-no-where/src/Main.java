import java.util.List;

class Main {
    static <T> void m(List<T> a, List<T> b) {}

    void test(List<? extends Main> list) {
        m(list, list);
    }
}
