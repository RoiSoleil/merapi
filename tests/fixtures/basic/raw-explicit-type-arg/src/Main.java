import java.util.Comparator;
public class Main {
    static class CC<E extends Comparable<? super E>> implements Comparator<E> {
        static <E extends Comparable<? super E>> CC<E> make() { return new CC<>(); }
        public int compare(E a, E b) { return a.compareTo(b); }
    }
    @SuppressWarnings("rawtypes")
    static final Comparator NATURAL = CC.<Comparable>make();
    @SuppressWarnings("unchecked")
    public static void main(String[] args) {
        System.out.println(NATURAL.compare("a", "b"));
        System.out.println(NATURAL.compare(2, 1));
    }
}
