import java.util.Collections;
import java.util.List;

class K {
    static abstract class Foo<T extends Foo<T>> implements Comparable {
        abstract T get();

        abstract List<T> all();
    }

    interface Bar<X> { }

    void sorts(Foo<?> f) {
        Collections.sort(f.all());
        Bar<String> b = (Bar<String>) f.get();
        List<String> l = (List<String>) f.get();
    }
}
