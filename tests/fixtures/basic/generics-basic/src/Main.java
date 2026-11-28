import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;

class Box<T> {
    private T value;
    T[] many;

    Box(T value) {
        this.value = value;
    }

    T get() {
        return value;
    }

    void set(T value) {
        this.value = value;
    }

    <R> R pick(R a, R b, boolean first) {
        return first ? a : b;
    }

    static <X extends Comparable<X>> X max(X a, X b) {
        return a.compareTo(b) >= 0 ? a : b;
    }
}

class Pair<A, B extends Number> {
    final A first;
    final B second;

    Pair(A first, B second) {
        this.first = first;
        this.second = second;
    }

    int secondInt() {
        return second.intValue();
    }

    A first() {
        return first;
    }
}

class IntBox extends Box<Integer> {
    IntBox(int v) {
        super(v);
    }

    int twice() {
        return get() * 2;
    }
}

public class Main {
    static int sum(List<Integer> values) {
        int total = 0;
        for (int v : values) {
            total += v;
        }
        return total;
    }

    static String join(Iterable<String> parts) {
        StringBuilder sb = new StringBuilder();
        for (String p : parts) {
            if (sb.length() > 0) {
                sb.append(",");
            }
            sb.append(p);
        }
        return sb.toString();
    }

    static <T> String describe(T t) {
        return "<" + t + ">";
    }

    public static void main(String[] args) {
        Box<String> b = new Box<String>("hello");
        String s = b.get();
        System.out.println(s.length());
        System.out.println(b.get().toUpperCase());
        b.set("world");
        System.out.println(b.get() + "!");
        IntBox ib = new IntBox(21);
        System.out.println(ib.twice());
        int unboxed = ib.get();
        System.out.println(unboxed + 1);
        List<Integer> list = new ArrayList<Integer>();
        list.add(1);
        list.add(2);
        list.add(3);
        System.out.println(sum(list));
        List<String> words = new ArrayList<String>();
        words.add("a");
        words.add("b");
        System.out.println(join(words));
        Map<String, Integer> m = new HashMap<String, Integer>();
        m.put("x", 10);
        int x = m.get("x");
        System.out.println(x);
        Iterator<String> it = words.iterator();
        while (it.hasNext()) {
            String w = it.next();
            System.out.println(w.charAt(0));
        }
        Pair<String, Long> p = new Pair<String, Long>("p", 7L);
        System.out.println(p.first().length() + p.secondInt());
        System.out.println(Box.<Integer>max(3, 9));
        System.out.println(b.<String>pick("l", "r", false));
        System.out.println(Main.<Double>describe(1.5));
        Object o = b.get();
        System.out.println(o);
    }
}
