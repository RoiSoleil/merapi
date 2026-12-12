import java.util.Map;
import java.util.function.Function;
import java.util.stream.Collector;
import java.util.stream.Stream;

public class MinContextOpWrapped {
    abstract class A {
        abstract class T<K> {
            abstract String f();
        }

        abstract <E> Function<E, E> id();

        abstract class ImmutableMap<K, V> implements Map<K, V> {}

        abstract <T, K, V> Collector<T, ?, ImmutableMap<K, V>> toImmutableMap(
                Function<? super T, ? extends K> k, Function<? super T, ? extends V> v);

        ImmutableMap<String, T<?>> test(Stream<T> stream) {
            return wrap(stream.collect(toImmutableMap(T::f, id())));
        }
    }

    static <X> X wrap(X x) {
        return x;
    }
}
