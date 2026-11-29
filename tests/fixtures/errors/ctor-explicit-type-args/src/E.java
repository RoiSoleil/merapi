import java.util.List;

public class E {
    static class B<T> {
        <U> B(U u) {
        }

        <U extends Number> B(List<U> us) {
        }
    }

    static class C extends B<String> {
        C() {
            <String>super(1);
        }

        C(int i) {
            <Integer, Long>super(i);
        }
    }

    void f(List<String> strings) {
        B<String> a = new <Long>B<>(3L);
        B<String> b = new <String>B<String>(2);
        B<String> c = new <Integer>B<String>(strings);
        B<String> d = new <Unknown>B<String>(4);
    }
}
