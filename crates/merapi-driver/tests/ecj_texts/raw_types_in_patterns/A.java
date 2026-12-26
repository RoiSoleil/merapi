import java.util.List;
import java.util.Map;

class A {
    record R(Class c, List<Class> d) {
    }

    @SuppressWarnings("rawtypes")
    record Quiet(Class c) {
    }

    Object pattern(Object o) {
        return o instanceof Class c ? c : null;
    }

    boolean finalPattern(Object o) {
        return o instanceof final Map.Entry e && e != null;
    }

    boolean arrayPattern(Object o) {
        return o instanceof Class[] c && c.length > 0;
    }

    boolean test(Object o) {
        return o instanceof Class;
    }

    Object label(Object o) {
        return switch (o) {
            case Class c -> c;
            default -> o;
        };
    }

    Object component(Object o) {
        return o instanceof R(Class c, List<Class> d) ? c : d();
    }

    Object d() {
        return null;
    }

    @SuppressWarnings("rawtypes")
    Object unnecessary(Object o) {
        return o instanceof Class c ? c : null;
    }

    Class<Enum> field;

    @SuppressWarnings({ "unchecked", "rawtypes" })
    Object argument(Class<?> c) {
        return (Class<Enum>) c;
    }

    Object cast(Class<?> c) {
        return (Class<List>) c;
    }
}
