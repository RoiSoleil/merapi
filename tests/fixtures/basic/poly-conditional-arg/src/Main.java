import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Optional;
public class Main {
    static final class H { final List<String> names; H(List<String> names) { this.names = names; } }
    static H make(List<String> names) {
        return new H(names == null ? Collections.emptyList() : Collections.unmodifiableList(names));
    }
    static int size(List<String> l) { return l.size(); }
    static <T> T first(List<T> l, T dflt) { return l.isEmpty() ? dflt : l.get(0); }
    static long num(long x) { return x; }
    static String s(Object o) { return "obj"; }
    static String s(Integer o) { return "int"; }
    static <T> T id(T t) { return t; }
    public static void main(String[] args) {
        System.out.println(make(null).names.size() + " " + make(List.of("a")).names);
        System.out.println(size(args.length > 0 ? new ArrayList<>() : List.of("x", "y")));
        String f = first(args.length == 0 ? Collections.emptyList() : List.of("z"), "d");
        System.out.println(f);
        System.out.println(num(args.length == 0 ? id(3) : 4L));
        System.out.println(s(args.length == 0 ? 1 : id(2)));
        System.out.println(s(args.length == 0 ? id(1) : "x"));
        Optional<List<String>> o = Optional.of(args.length == 0 ? Collections.emptyList() : new ArrayList<>());
        System.out.println(o.get());
        List<String> nested = args.length == 0 ? (args.length > 1 ? Collections.emptyList() : List.of("n")) : new ArrayList<>();
        System.out.println(nested);
        System.out.println(size(args.length == 0 ? (args.length > 1 ? Collections.emptyList() : List.of("n", "m", "o")) : new ArrayList<>()));
    }
}
