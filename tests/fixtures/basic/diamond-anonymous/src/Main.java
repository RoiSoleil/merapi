import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.concurrent.Callable;
import java.util.function.Function;
import java.util.function.Supplier;
public class Main {
    static abstract class Adapter<T> {
        final String tag;
        Adapter(String tag) { this.tag = tag; }
        Adapter() { this("none"); }
        abstract T read();
        public String toString() { return tag + ":" + read(); }
    }
    static class Box<T> {
        T value;
        Box(T value) { this.value = value; }
        T get() { return value; }
    }
    static abstract class TypeToken<T> {
        String name() {
            return ((java.lang.reflect.ParameterizedType) getClass().getGenericSuperclass()).getActualTypeArguments()[0].getTypeName();
        }
    }
    class Inner<T> { T t; Inner(T t) { this.t = t; } T get() { return t; } }
    String field = "outer";
    static <T> T call(Supplier<T> s) { return s.get(); }
    static <T> List<T> listOf(Adapter<T> a) { List<T> l = new ArrayList<>(); l.add(a.read()); return l; }
    static String show(Box<String> b) { return "box " + b.get(); }
    void inst() throws Exception {
        Inner<Integer> in = new Inner<>(7) { Integer get() { return t + 1 + field.length(); } };
        System.out.println(in.get());
        Callable<String> c = new Callable<>() { public String call() { return field + "!"; } };
        System.out.println(c.call());
    }
    public static void main(String[] args) throws Exception {
        Adapter<String> a = new Adapter<>() { String read() { return "x"; } };
        System.out.println(a);
        Adapter<Integer> b = new Adapter<>("tag") { Integer read() { return 42; } };
        System.out.println(b);
        Supplier<String> s = new Supplier<>() { public String get() { return "y"; } };
        System.out.println(s.get());
        String z = call(new Supplier<>() { public String get() { return "z"; } }); System.out.println(z);
        System.out.println(listOf(new Adapter<>() { Long read() { return 5L; } }));
        System.out.println(show(new Box<>("q") { String get() { return value + "!"; } }));
        Box<List<String>> bl = new Box<>(new ArrayList<>()) { };
        bl.get().add("e");
        System.out.println(bl.get());
        TypeToken<List<String>> tt = new TypeToken<>() { };
        System.out.println(tt.name());
        Comparator<String> cmp = new Comparator<>() { public int compare(String x, String y) { return y.compareTo(x); } };
        List<String> l = new ArrayList<>(List.of("a", "c", "b"));
        l.sort(cmp);
        System.out.println(l);
        Function<Integer, Box<Integer>> f = i -> new Box<>(i) { Integer get() { return value * 2; } };
        System.out.println(f.apply(21).get());
        Supplier<Supplier<String>> ss = () -> new Supplier<>() { public String get() { return "nested"; } };
        System.out.println(ss.get().get());
        new Main().inst();
    }
}
