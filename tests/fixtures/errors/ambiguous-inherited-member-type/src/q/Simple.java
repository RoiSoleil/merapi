package q;

public class Simple extends p.Both {
    T field;

    <X extends T> T method(T parameter) throws T {
        T local;
        Object o = new T();
        Class<?> c = T.class;
        java.util.function.Supplier<Object> s = T::new;
        return o instanceof T ? null : (T) o;
    }

    int k = T.K;

    class Nested extends T {
        java.util.List<T> list;
        T[] array;
    }

    @T
    int annotated;

    Object inner = this.new In();
    Hidden notAmbiguousForSubclasses;
}
