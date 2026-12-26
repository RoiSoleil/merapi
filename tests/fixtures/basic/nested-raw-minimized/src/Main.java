import java.util.*;

public class Main {
    static class P<T> {
        final Object value;

        P(Object value) {
            this.value = value;
        }

        static <X> P<X> of(List<X> list) {
            return new P<>(list);
        }

        public String toString() {
            return "P" + value;
        }
    }

    static <T> List<T> copy(Collection<? extends T> c) {
        return new ArrayList<>(c);
    }

    static <T> T id(T t) {
        return t;
    }

    static <E> List<E> one(E e) {
        return new ArrayList<>(List.of(e));
    }

    public static void main(String[] args) {
        P raw = new P("raw");
        List list = List.of("list");
        P<P<String>> a = P.of(new ArrayList<>(List.of(raw)));
        P<List<String>> b = P.of(Collections.unmodifiableList(Arrays.asList(list)));
        P<P<String>> c = P.of(copy(one(raw)));
        List<P<String>> d = id(copy(one(raw)));
        P<List<P<String>>> e = P.of(List.of(new ArrayList<>(List.of(raw))));
        List<List<String>> f = id(id(new LinkedList<>(Arrays.asList(list, list))));
        System.out.println(a + " " + b + " " + c + " " + d + " " + e + " " + f);
    }
}
