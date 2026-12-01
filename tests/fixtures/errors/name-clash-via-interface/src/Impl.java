import java.util.List;

interface Sink<T> {
    void accept(T t);
}

interface StringSink extends Sink<String> {}

abstract class Impl implements StringSink {
    public void accept(Object o) {}
}

interface Eq<T> {
    boolean equals(T t);
}

class Holder<E> {
    void put(List<E> values) {}
}

class IntHolder extends Holder<Integer> {
    void put(List<String> values) {}
}
