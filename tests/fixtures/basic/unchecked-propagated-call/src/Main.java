import java.util.*;
import java.util.concurrent.*;
import java.util.function.*;

public class Main {
    static class H<K, V> {
        final Object value;

        H(K key, Future<V> future) {
            value = future == null ? key : future;
        }

        static <A, B> H<A, B> of(A key, Future<B> future) {
            return new H<>(key, future);
        }
    }

    static List raw() {
        return new ArrayList(List.of("b"));
    }

    static <T> T id(T t) {
        return t;
    }

    static <T, U> U apply(Function<T, U> f, T t) {
        return f.apply(t);
    }

    static <T> List<T> copy(Collection<? extends T> c) {
        return new ArrayList<>(c);
    }

    static <T> T first(T a, T b) {
        return a;
    }

    static <E> List<E> one(E e) {
        return new ArrayList<>(List.of(e));
    }

    static <X> int size(List<List<X>> l) {
        return l.size();
    }

    static int strings(List<String> l) {
        return l.size();
    }

    public static void main(String[] args) {
        Future future = null;
        List<H<String, Integer>> l = new ArrayList<>();
        l.add(new H<>("a", future));
        l.add(H.of("b", future));
        H<String, Integer> h = new H<>("c", future);
        l.add(h);
        System.out.println(l.size() + " " + l.get(0).value + l.get(1).value);
        List<List<String>> ll = new ArrayList<>();
        ll.add(copy(apply(q -> q, raw())));
        ll.add(first(copy(raw()), null));
        System.out.println(ll);
        System.out.println(strings(copy(apply(q -> q, raw()))));
        System.out.println(strings(first(copy(raw()), null)));
        System.out.println(strings(apply(q -> q, raw())));
        List<List<String>> nested = id(one(raw()));
        List<List<String>> direct = one(raw());
        System.out.println(nested + " " + direct);
        System.out.println(Main.<String>size(one(raw())));
    }
}
