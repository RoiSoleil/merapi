import java.util.List;

class V {
    static void sink(Object o) {
    }

    static void sinkArray(Object[] o) {
    }

    @SafeVarargs
    static <T> T[] m(T... args) {
        Object o = args;
        Object[] arr = args;
        T[] same = args;
        sink(args);
        sinkArray(args);
        Object c = (Object) args;
        java.util.Objects.requireNonNull(args, "args");
        return args;
    }

    @SafeVarargs
    static Object n(List<String>... lists) {
        Object[] a = lists;
        return lists;
    }

    @SafeVarargs
    static <T> void listed(List<T[]> l, T... a) {
        l.add(a);
    }

    public <T> void notTrusted(T... args) {
        Object o = args;
    }

    static <T> Object plain(T... args) {
        Object o = args;
        return args;
    }
}
