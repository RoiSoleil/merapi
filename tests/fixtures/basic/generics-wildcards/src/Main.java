import java.util.ArrayList;
import java.util.Collection;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

interface Shape {
    double area();
}

class Square implements Shape {
    final double side;

    Square(double side) {
        this.side = side;
    }

    public double area() {
        return side * side;
    }
}

class Registry<K extends Comparable<K>, V> {
    private final Map<K, List<V>> entries = new HashMap<K, List<V>>();

    void add(K key, V value) {
        List<V> list = entries.get(key);
        if (list == null) {
            list = new ArrayList<V>();
            entries.put(key, list);
        }
        list.add(value);
    }

    List<V> get(K key) {
        return entries.get(key);
    }

    int count() {
        int n = 0;
        for (List<V> l : entries.values()) {
            n += l.size();
        }
        return n;
    }
}

class Stack<E> {
    private E[] items;
    private int size;

    @SuppressWarnings("unchecked")
    Stack(int capacity) {
        items = (E[]) new Object[capacity];
    }

    void push(E e) {
        items[size++] = e;
    }

    E pop() {
        return items[--size];
    }

    boolean isEmpty() {
        return size == 0;
    }

    void pushAll(Collection<? extends E> src) {
        for (E e : src) {
            push(e);
        }
    }

    void popAll(Collection<? super E> dst) {
        while (!isEmpty()) {
            dst.add(pop());
        }
    }
}

class Failer<X extends Exception> {
    void fail(X x) throws X {
        throw x;
    }
}

public class Main {
    static double total(List<? extends Shape> shapes) {
        double sum = 0;
        for (Shape s : shapes) {
            sum += s.area();
        }
        return sum;
    }

    static int sizeOf(Collection<?> c) {
        return c.size();
    }

    static void fill(List<? super Integer> sink, int n) {
        for (int i = 0; i < n; i++) {
            sink.add(i);
        }
    }

    static <T extends Comparable<? super T>> boolean ordered(T a, T b) {
        return a.compareTo(b) <= 0;
    }

    static <T> void show(T... values) {
        StringBuilder sb = new StringBuilder();
        for (T v : values) {
            sb.append(v).append(';');
        }
        System.out.println(sb);
    }

    static <N extends Number> long sum(List<N> nums) {
        long s = 0;
        for (N n : nums) {
            s += n.longValue();
        }
        return s;
    }

    public static void main(String[] args) throws Exception {
        List<Square> squares = new ArrayList<Square>();
        squares.add(new Square(2));
        squares.add(new Square(3));
        System.out.println(total(squares));
        System.out.println(sizeOf(squares));
        List<Number> sink = new ArrayList<Number>();
        fill(sink, 4);
        System.out.println(sink);
        List<? extends Number> view = sink;
        Number first = view.get(0);
        System.out.println(first.intValue() + view.size());
        System.out.println(Main.<String>ordered("a", "b"));
        Main.<String>show("x", "y");
        Main.<Integer>show(1, 2, 3);
        System.out.println(Main.<Integer>sum(new ArrayList<Integer>()));
        Registry<String, Integer> r = new Registry<String, Integer>();
        r.add("a", 1);
        r.add("a", 2);
        r.add("b", 3);
        System.out.println(r.get("a") + " " + r.count());
        Stack<String> st = new Stack<String>(10);
        List<String> in = new ArrayList<String>();
        in.add("p");
        in.add("q");
        st.pushAll(in);
        List<Object> out = new ArrayList<Object>();
        st.popAll(out);
        System.out.println(out);
        Map<String, ? extends Number> m = new HashMap<String, Integer>();
        System.out.println(m.isEmpty());
        Class<?> k = "s".getClass();
        System.out.println(k.getName());
        try {
            new Failer<IllegalStateException>().fail(new IllegalStateException("boom"));
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
    }
}
