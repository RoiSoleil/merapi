import java.lang.annotation.ElementType;
import java.lang.annotation.Target;
import java.util.List;
import java.util.Map;

@Target(ElementType.TYPE_USE)
@interface Nil { }

@Target(ElementType.TYPE_USE)
@interface Val { int value(); }

class Main<T extends @Nil Object> {
    static class Two<A extends @Nil Number & @Nil Runnable, B extends List<@Nil String>> {
        void set(A a, B b) {
            String s = a;
            int i = b;
        }
    }

    void take(@Nil String s, List<@Nil String> l, @Nil String @Nil [] a, Map.@Nil Entry<String, @Nil T> e) { }

    void rest(@Nil Object... all) { }

    static <Z extends @Nil Object> Z pick(@Nil Z z, @Nil Z... more) { return z; }

    private static <I extends Iterable<?>> Iterable<I> pollute(@Nil I... elements) { return null; }

    void calls(T t) {
        int i = t;
        String s = pick(1, 2);
        Missing m;
    }
}

interface Parent { boolean same(@Nil Object o); }

interface Child extends Parent { long same(@Nil Object o); }
