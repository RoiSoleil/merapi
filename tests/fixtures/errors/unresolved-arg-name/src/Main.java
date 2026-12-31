import java.util.List;

class Main {
    static class Raw<E> {
        Raw(List<E> items, Object extra) {}
    }

    void test(List items) {
        new Raw<>(items, missing);
        new Raw<>(items, missing.field);
    }
}
