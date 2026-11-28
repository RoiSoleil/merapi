import java.util.ArrayList;
import java.util.List;

class Box<T> {
    T value;

    T get() {
        return value;
    }

    void set(T t) {
        value = t;
    }

    <R extends Number> R conv(R r) {
        return r;
    }
}

public class Use {
    void assign(Box<String> b, List<Integer> ints) {
        Integer i = b.get();
        List<String> strings = ints;
        b.set(42);
        int n = b.get();
    }

    void wildcards(List<? extends Number> nums, List<? super Integer> sink) {
        Number first = nums.get(0);
        sink.add(3);
        Integer bad = nums.get(0);
    }

    <T extends Number> void bound(T t) {
        int v = t.intValue();
        t.length();
    }

    void explicit(Box<String> b) {
        b.<Integer, Long>conv(1);
        b.<String>conv("s");
        Integer ok = b.<Integer>conv(5);
    }

    void each(List<String> list) {
        for (Integer i : list) {
        }
        for (String s : 42) {
        }
    }

    void casts(List<String> list) {
        List<Integer> li = (List<Integer>) list;
        ArrayList<String> al = (ArrayList<String>) list;
    }
}
