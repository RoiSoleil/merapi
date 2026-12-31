import java.util.List;

class Base<T> {
    void pick(T value) {}
}

class Collision extends Base<String> {
    void pick(List<String> value) {}
    void other(List<Integer> value) {}
    void pick(List<Integer> value) {}
    void pick(String value) {}
    void pick(Object value) {}
}
