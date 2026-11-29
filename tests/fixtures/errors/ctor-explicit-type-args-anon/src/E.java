import java.util.List;

public class E {
    static class B<T> {
        <U> B(U u) {
        }

        <U extends Number> B(List<U> us) {
        }
    }

    void f(List<String> strings) {
        B<String> a = new <Integer>B<>(1) {};
        B<String> b = new <String>B<String>(2) {};
        B<String> c = new <Integer>B<String>(strings) {};
        B<String> d = new <Integer, Long>B<String>(3) {};
        B<String> ok = new <Integer>B<String>(4) {};
    }
}
