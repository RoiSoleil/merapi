import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;

class Version implements Comparable<Version> {
    final int major;
    final int minor;

    Version(int major, int minor) {
        this.major = major;
        this.minor = minor;
    }

    public int compareTo(Version o) {
        if (major != o.major) {
            return major - o.major;
        }
        return minor - o.minor;
    }

    public String toString() {
        return major + "." + minor;
    }
}

abstract class Node<T> {
    abstract T value();

    void accept(T t) {
        System.out.println("node " + t);
    }
}

class StringNode extends Node<String> {
    String value() {
        return "str";
    }

    void accept(String s) {
        System.out.println("string node " + s.length());
    }
}

interface Source<T> {
    T next();
}

class Counter implements Source<Integer> {
    int n;

    public Integer next() {
        return n++;
    }
}

class Holder<T extends Number> {
    T held;

    void hold(T t) {
        held = t;
    }

    T get() {
        return held;
    }
}

class IntHolder extends Holder<Integer> {
    void hold(Integer t) {
        super.hold(t + 1);
    }
}

class ByLength implements Comparator<String> {
    public int compare(String a, String b) {
        return a.length() - b.length();
    }
}

public class Main {
    static <T extends Comparable<T>> T max(List<T> list) {
        T best = null;
        for (T t : list) {
            if (best == null || t.compareTo(best) > 0) {
                best = t;
            }
        }
        return best;
    }

    public static void main(String[] args) {
        List<Version> versions = new ArrayList<Version>();
        versions.add(new Version(1, 2));
        versions.add(new Version(2, 0));
        versions.add(new Version(1, 10));
        System.out.println(Main.<Version>max(versions));
        Comparable<Version> c = versions.get(0);
        System.out.println(c.compareTo(versions.get(1)));
        Node<String> node = new StringNode();
        node.accept("abc");
        System.out.println(node.value());
        Source<Integer> src = new Counter();
        src.next();
        System.out.println(src.next() + 40);
        Holder<Integer> h = new IntHolder();
        h.hold(41);
        System.out.println(h.get());
        Comparator<String> cmp = new ByLength();
        System.out.println(cmp.compare("aa", "b"));
        List<String> words = new ArrayList<String>();
        words.add("ccc");
        words.add("a");
        words.add("bb");
        Collections.<String>sort(words, cmp);
        System.out.println(words);
    }
}
