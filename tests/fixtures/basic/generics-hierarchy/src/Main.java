import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

interface Mapper<A, B> {
    B apply(A a);

    default B applyTwice(A a, Mapper<B, A> back) {
        return apply(back.apply(apply(a)));
    }
}

class Length implements Mapper<String, Integer> {
    public Integer apply(String s) {
        return s.length();
    }
}

class Repeat implements Mapper<Integer, String> {
    public String apply(Integer n) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < n; i++) {
            sb.append('x');
        }
        return sb.toString();
    }
}

abstract class Container<T> implements Iterable<T> {
    protected final List<T> items = new ArrayList<T>();

    void add(T t) {
        items.add(t);
    }

    public Iterator<T> iterator() {
        return items.iterator();
    }

    abstract T combine(T a, T b);

    T fold(T zero) {
        T acc = zero;
        for (T t : this) {
            acc = combine(acc, t);
        }
        return acc;
    }
}

class Sums extends Container<Integer> {
    Integer combine(Integer a, Integer b) {
        return a + b;
    }
}

class Lists<E> extends Container<List<E>> {
    List<E> combine(List<E> a, List<E> b) {
        List<E> out = new ArrayList<E>(a);
        out.addAll(b);
        return out;
    }
}

class Tree<K extends Comparable<K>, V> {
    private K key;
    private V value;
    private Tree<K, V> left;
    private Tree<K, V> right;

    Tree(K key, V value) {
        this.key = key;
        this.value = value;
    }

    void put(K k, V v) {
        int c = k.compareTo(key);
        if (c == 0) {
            value = v;
        } else if (c < 0) {
            if (left == null) {
                left = new Tree<K, V>(k, v);
            } else {
                left.put(k, v);
            }
        } else if (right == null) {
            right = new Tree<K, V>(k, v);
        } else {
            right.put(k, v);
        }
    }

    V get(K k) {
        int c = k.compareTo(key);
        if (c == 0) {
            return value;
        }
        Tree<K, V> next = c < 0 ? left : right;
        return next == null ? null : next.get(k);
    }
}

public class Main {
    static <T> T first(Iterable<T> it) {
        for (T t : it) {
            return t;
        }
        return null;
    }

    public static void main(String[] args) {
        Mapper<String, Integer> len = new Length();
        System.out.println(len.applyTwice("abc", new Repeat()));
        Sums s = new Sums();
        s.add(1);
        s.add(2);
        s.add(39);
        System.out.println(s.fold(0));
        Lists<String> ls = new Lists<String>();
        List<String> a = new ArrayList<String>();
        a.add("a");
        List<String> b = new ArrayList<String>();
        b.add("b");
        ls.add(a);
        ls.add(b);
        System.out.println(ls.fold(new ArrayList<String>()));
        System.out.println(Main.<Integer>first(s));
        Tree<String, Integer> t = new Tree<String, Integer>("m", 1);
        t.put("c", 2);
        t.put("x", 3);
        System.out.println(t.get("c") + t.get("x") + t.get("m"));
        System.out.println(t.get("zz"));
        int total = 0;
        for (Integer i : s) {
            total += i;
        }
        System.out.println(total);
        for (List<String> l : ls) {
            System.out.println(l.get(0).toUpperCase());
        }
    }
}
