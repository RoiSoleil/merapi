import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.Set;
import java.util.function.BiConsumer;
import java.util.function.Function;
import java.util.function.Supplier;
import java.util.stream.Stream;

public class Main {
    static class Foo<T> {
        final String made;

        <X> Foo(X x) {
            made = "foo(" + x + ")";
        }
    }

    static String make(Function<Object, Foo<String>> f) {
        return f.apply(42).made;
    }

    static <T> int fill(List<T> l, BiConsumer<List<T>, T> c) {
        c.accept(l, l.get(0));
        return l.size();
    }

    @SuppressWarnings("rawtypes")
    static List<String> names(List raw) {
        return List.of("raw" + raw.size());
    }

    static List<String> names(Set<String> s) {
        return List.of("set" + s.size());
    }

    static <T> T apply(Function<List<Integer>, T> f) {
        return f.apply(List.of(1, 2));
    }

    static String take(Function<List<Integer>, List<String>> f) {
        return "typed " + f.apply(List.of(3));
    }

    @SuppressWarnings("rawtypes")
    static String take(Supplier<List> f) {
        return "supplier";
    }

    interface HasName<T extends HasName<T>> {
        String getName();
    }

    record Named(String name) implements HasName<Named> {
        public String getName() {
            return name;
        }
    }

    @SuppressWarnings("rawtypes")
    static <T extends HasName<T>> Optional<String> first(Stream<HasName> s) {
        return s.map(HasName<T>::getName).findFirst();
    }

    static <T> int count(List<T> l) {
        return l.size();
    }

    static <R> R map(Function<Integer, R> f) {
        return f.apply(1);
    }

    @SuppressWarnings("unchecked")
    public static void main(String[] args) {
        System.out.println(make(Foo::new));
        List<?> wild = new ArrayList<>(List.of("a"));
        System.out.println(fill(wild, List::add));
        Object o = apply(Main::names);
        System.out.println(o);
        System.out.println(take(Main::names));
        System.out.println(first(Stream.of(new Named("n"))));
        List<?>[] lists = {List.of("a"), List.of(1, 2)};
        int n = map(i -> count(lists[i]));
        List<?> picked = map(i -> lists[i]);
        System.out.println(n + " " + picked);
    }
}
