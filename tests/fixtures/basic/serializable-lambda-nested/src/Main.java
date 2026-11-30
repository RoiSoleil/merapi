import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.ObjectInputStream;
import java.io.ObjectOutputStream;
import java.io.Serializable;
import java.lang.invoke.SerializedLambda;
import java.lang.reflect.Method;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main implements Serializable {
    interface SerSupplier<T> extends Supplier<T>, Serializable {
    }

    interface SerFunction<A, B> extends Function<A, B>, Serializable {
    }

    interface Handler {
        Object handle(Object value, SerSupplier<Object[]> args);
    }

    static final List<SerSupplier<?>> made = new java.util.ArrayList<>();

    static final SerFunction<String, SerSupplier<String>> FIELD =
            s -> () -> "field " + s;

    static final SerFunction<List<String>, SerSupplier<String>> PARAM =
            l -> () -> l.get(0) + l.size();

    static SerSupplier<String> fromInit;

    final SerSupplier<String> fromCtor;

    static {
        Runnable r = () -> {
            String local = "init";
            fromInit = () -> local + "!";
        };
        r.run();
    }

    final String name;

    Main(String name) {
        this.name = name;
        Function<Map<String, Integer>, SerSupplier<String>> f = m -> () -> name + m.get("n");
        this.fromCtor = f.apply(Map.of("n", 4));
    }

    static Handler recorder() {
        return (value, args) -> {
            made.add(args);
            return value;
        };
    }

    static Object capture(Object value, Map<String, Object> map) {
        return Optional.ofNullable(recorder())
                .map(h -> h.handle(value, () -> new Object[] {value, map.get("key")}))
                .orElse(value);
    }

    static SerSupplier<SerSupplier<String>> serInSer(List<String> items, int n) {
        return () -> () -> items.get(0) + n;
    }

    static <T extends Comparable<T>> SerSupplier<String> generic(T a, T b) {
        Function<T, SerSupplier<String>> f = x -> {
            List<T> both = List.of(x, b);
            return () -> "max " + (x.compareTo(b) >= 0 ? x : both.get(1));
        };
        return f.apply(a);
    }

    SerSupplier<String> withThis(String suffix) {
        Function<Integer, SerSupplier<String>> f = k -> {
            Runnable deeper = () -> made.add((SerSupplier<String>) () -> name + suffix + k);
            deeper.run();
            return () -> name + k;
        };
        return f.apply(7);
    }

    static Object roundTrip(Object o) throws Exception {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (ObjectOutputStream out = new ObjectOutputStream(bytes)) {
            out.writeObject(o);
        }
        try (ObjectInputStream in = new ObjectInputStream(new ByteArrayInputStream(bytes.toByteArray()))) {
            return in.readObject();
        }
    }

    static String implName(Object lambda) throws Exception {
        Method m = lambda.getClass().getDeclaredMethod("writeReplace");
        m.setAccessible(true);
        SerializedLambda s = (SerializedLambda) m.invoke(lambda);
        return s.getImplMethodName() + s.getImplMethodSignature();
    }

    static void show(Object lambda) throws Exception {
        Object copy = roundTrip(lambda);
        Object value = ((Supplier<?>) copy).get();
        if (value instanceof Object[] array) {
            value = java.util.Arrays.toString(array);
        } else if (value instanceof Supplier<?> inner) {
            value = "supplier of " + inner.get();
        }
        System.out.println(implName(lambda) + " -> " + value);
    }

    public static void main(String[] args) throws Exception {
        capture("v", Map.of("key", "k"));
        show(made.get(0));
        SerSupplier<SerSupplier<String>> outer = serInSer(List.of("item"), 3);
        show(outer);
        show(((SerSupplier<?>) roundTrip(outer)).get());
        show(generic("a", "b"));
        show(generic(5, 2));
        show(new Main("me").withThis("+"));
        show(made.get(made.size() - 1));
        show(FIELD.apply("x"));
        show(fromInit);
        show(PARAM.apply(List.of("p", "q")));
        show(new Main("c").fromCtor);
    }
}
