import java.util.List;
import java.util.function.Supplier;

interface Source<T> {
    T next();

    T next();

    List<? extends T> all(int n);
}

class Impl<X> implements Source<X> {
    public X next() { return null; }
}

abstract class Owner<T> extends Missing<Owner<T>.Inner> { }

abstract class Second<T> implements Comparable<Second<T>.Inner> { }

class Trust<O> {
    @SafeVarargs
    final List<O> list() { return null; }

    <E extends Exception> void run(Supplier<? extends E> s, Supplier<? extends Exception> t) {
        throw t.get();
    }

    static <A> void one(List<A> a, List<A> b) { }

    void two(List<?> a, List<? super Integer> b) {
        one(a, b);
        List<O> c = b;
        a = b.get(0);
        a.add(b.get(0));
    }
}
