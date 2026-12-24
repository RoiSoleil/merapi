import java.util.List;

class Main {
    static void boxed(Integer i) {}
    static void list(List<Integer> l) {}
    static <T> T id(T t) { return t; }

    void m(boolean p) {
        boxed(p ? p ? 1 : "a" : 1);
        boxed(p ? id("a") : 1);
        list(p ? List.of("") : List.of(1));
    }
}
