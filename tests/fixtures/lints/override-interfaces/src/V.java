import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.function.Function;

interface I {
    void a(String... s);

    void b(String[] s);

    @Deprecated
    void old();

    @Deprecated(forRemoval = true)
    void gone();
}

interface J extends I {
    void a(String[] s);
}

class C implements I {
    public void a(String[] s) {
    }

    public void b(String... s) {
    }

    public void old() {
    }

    public void gone() {
    }
}

class Sub extends C implements I {
    public void old() {
    }

    public void gone() {
    }
}

abstract class D {
    abstract void c(int... x);
}

class E extends D {
    void c(int[] x) {
    }
}

class Poly {
    static class W<T> implements Comparable<W<T>> {
        public int compareTo(W<T> o) {
            return 0;
        }
    }

    static <T extends Comparable<? super T>> T max(List<T> list) {
        return list.get(0);
    }

    static <R> R apply(Function<W, R> f, W w) {
        return f.apply(w);
    }

    <X> void nested(List<W> raw, List<X> other) {
        W first = apply(w -> max(raw), null);
        Collections.sort(new ArrayList<W>(raw));
    }
}
