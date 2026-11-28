import java.util.*;
import java.util.Map.Entry;
import java.util.function.*;

public class N<T> {
    T value;
    N(T value) { this.value = value; }

    class Box {
        T get() { return value; }
        List<T> list() { List<T> l = new ArrayList<>(); l.add(value); return l; }
    }

    static class Counter {
        private int count;
        private void inc() { count++; }
    }

    interface Shape { double area(); }

    static abstract class Base {
        final String name;
        Base(String name) { this.name = name; }
        abstract String describe();
        public String toString() { return name + ":" + describe(); }
    }

    private Object field = new Object() { public String toString() { return "field-anon"; } };

    static Shape square(final double side) {
        return new Shape() { public double area() { return side * side; } };
    }

    String run(int n) {
        int total = 0;
        for (int i = 0; i < n; i++) {
            final int j = i;
            Supplier<String> s = new Supplier<String>() {
                public String get() { return "s" + j + value; }
            };
            total += s.get().length();
        }
        class Acc {
            int sum;
            void add(int v) { sum += v + total(); }
            int total() { return n; }
        }
        Acc a = new Acc();
        a.add(1);
        a.add(2);
        class Sub extends Acc {
            int twice() { return sum * 2 + n; }
        }
        Base b = new Base("anon" + n) {
            String describe() { return "d" + value; }
        };
        return total + " " + a.sum + " " + new Sub().twice() + " " + b;
    }

    public static void main(String[] args) {
        N<String> n = new N<>("v");
        N<String>.Box box = n.new Box();
        System.out.println(box.get() + box.list());
        Counter c = new Counter();
        c.inc();
        c.inc();
        System.out.println(c.count);
        System.out.println(square(3).area());
        System.out.println(n.field);
        System.out.println(n.run(3));
        Map<String, Integer> m = new TreeMap<>();
        m.put("a", 1);
        for (Entry<String, Integer> e : m.entrySet()) {
            System.out.println(e.getKey() + e.getValue());
        }
        Map.Entry<String, Integer> first = m.entrySet().iterator().next();
        System.out.println(first);
        Thread.State st = Thread.State.NEW;
        System.out.println(st);
    }
}
