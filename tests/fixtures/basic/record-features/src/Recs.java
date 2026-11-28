import java.util.*;

interface Shape { double area(); }

record Circle(double r) implements Shape {
    static final Circle UNIT = new Circle(1);
    Circle {
        if (r < 0) throw new IllegalArgumentException("negative: " + r);
    }
    public double area() { return Math.PI * r * r; }
    static Circle of(double r) { return new Circle(r); }
}

record Pair<A, B>(A first, B second) {
    <C> Pair<A, C> withSecond(C c) { return new Pair<>(first, c); }
    record Nested(int depth) { }
}

record Bag(String name, int... counts) {
    int total() {
        int t = 0;
        for (int c : counts) t += c;
        return t;
    }
}

public class Recs {
    public static void main(String[] args) {
        Circle c = Circle.of(2);
        System.out.printf("%.3f %s %s%n", c.area(), c, Circle.UNIT.equals(new Circle(1.0)));
        Pair<String, Integer> p = new Pair<>("a", 1);
        Pair<String, List<String>> q = p.withSecond(List.of("x"));
        System.out.println(p + " " + q + " " + q.second().size() + " " + new Pair.Nested(3));
        System.out.println(new Bag("b", 1, 2, 3).total() + " " + new Bag("e").counts().length);
        record Local(String s, long n) {
            String twice() { return s + s; }
        }
        Local l = new Local("ab", 7L);
        System.out.println(l + " " + l.twice() + " " + l.hashCode() + " " + new Local("ab", 7L).hashCode());
        Set<Local> set = new HashSet<>(List.of(l, new Local("ab", 7L), new Local("c", 1)));
        System.out.println(set.size());
        try {
            new Circle(-1);
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(Circle.class.isRecord() + " " + Circle.class.getRecordComponents().length + " " + Circle.class.getRecordComponents()[0].getName());
    }
}
