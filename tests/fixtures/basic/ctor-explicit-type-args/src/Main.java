import java.util.Collections;
import java.util.List;

public class Main {
    static class B<T> {
        final String how;

        <U> B(U u) {
            how = "U " + u;
        }

        <U extends Number> B(List<U> us) {
            how = "list " + us.size();
        }

        class In {
            <V> In(V v) {
                System.out.println("In " + v + " of " + how);
            }
        }
    }

    static class C extends B<String> {
        C() {
            <Integer>super(1);
        }
    }

    static <T> T id(T t) {
        return t;
    }

    public static void main(String[] args) {
        System.out.println(new C().how);
        System.out.println(new <Integer>B<String>(2).how);
        System.out.println(new <Integer>B<String>(Collections.emptyList()).how);
        System.out.println(new <String>B<Object>(id("s")).how);
        B<String> b = new <Long>B<String>(3L);
        System.out.println(b.how);
        b.new <Character>In('c');
    }
}
