import java.util.Map;
import java.util.function.Function;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class Main {
    static class T {
        String f() { return "x"; }
    }

    static <E> Function<E, ? extends E> id() {
        return e -> e;
    }

    static <A> A apply(Function<? super A, ? extends A> f, A a) {
        return f.apply(a);
    }

    public static void main(String[] args) {
        T t = new T();
        Map<String, Object> map = Stream.of(t).collect(Collectors.toMap(T::f, id()));
        System.out.println(map.get("x") == t ? "ok" : "bad");
        System.out.println(apply(id(), "y"));
    }
}
