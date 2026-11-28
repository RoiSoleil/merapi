import java.util.List;

public class Rec {
    record Point(int x, int y) { }
    record Named<T>(String name, T value, List<T> all) implements Comparable<Named<T>> {
        Named {
            if (name == null) throw new IllegalArgumentException();
        }
        Named(String name) { this(name, null, List.of()); }
        static int count = 0;
        public String name() { return name.toUpperCase(); }
        public int compareTo(Named<T> o) { return name.compareTo(o.name); }
    }
    record Range(long lo, double hi, boolean b, char c) {
        Range(long lo, double hi, boolean b, char c) {
            this.lo = lo;
            this.hi = hi;
            this.b = b;
            this.c = c;
        }
    }
    record Empty() { }
    public static void main(String[] args) {
        Point p = new Point(1, 2);
        System.out.println(p + " " + p.x() + " " + p.equals(new Point(1, 2)) + " " + (p.hashCode() == new Point(1, 2).hashCode()));
        Named<Integer> n = new Named<>("a", 1, List.of(1));
        System.out.println(n + " " + n.name() + " " + new Named<String>("b"));
        System.out.println(new Range(1, 2.5, true, 'c') + " " + new Empty());
    }
}
