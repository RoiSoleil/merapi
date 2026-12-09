import java.io.Serializable;
import java.util.function.*;

class V<T> {
    class In {}
    static class Box<X> { class Item {} }
    static Box<String> box = new Box<>();
    static Function<String[], java.util.List<String>> st = java.util.Arrays::asList;
    static BiFunction<String, String, java.util.List<String>> st2 = java.util.Arrays::asList;
    Supplier<In> a = In::new;
    Supplier<Supplier<In>> b = () -> In::new;
    interface SS<R> extends Supplier<R>, Serializable {}
    SS<In> c = In::new;
    Function<Integer, int[]> d = int[]::new;
    Supplier<In> e;
    {
        e = In::new;
    }
    void m() {
        Supplier<In> f = In::new;
    }
}
