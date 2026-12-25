import java.util.Comparator;

class Main<T extends Number> {
    T<?> field;

    <R> R missing(R r) {
        return;
    }

    static class Header<H> extends H {}

    static <P> void parameter(P<String> p) {}

    interface Repository<E, K> {
        <S extends K> S save(S s);
    }

    abstract static class Strings implements Repository<Object, String> {
        public String save(String s) {
            return s;
        }
    }
}
