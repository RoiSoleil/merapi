import java.util.*;
import java.util.function.*;

class Boxes<T> {
    int count;
    Integer boxed;
    static int shared;
    Boxes<T> next;

    int update(int first, final int second, int... rest) {
        first = 1;
        (first) += 3;
        first++;
        rest = null;
        if (false) {
            first = 9;
        }
        IntUnaryOperator twice = z -> {
            z = z * 2;
            return z;
        };
        try {
            shared = 1;
        } catch (RuntimeException e) {
            e = null;
        }
        return first;
    }

    void fields() {
        count = 1;
        this.count = 2;
        next.count = shared;
        Runnable r = () -> (count)++;
        new Object() {
            int own;

            void run() {
                own = count;
            }
        };
    }

    void boxes(Integer i, Character c, Boolean b, Object o, List<Integer> list, int[] ints, Integer[] array) {
        int x = i;
        long wide = i;
        Byte small = 1;
        Short cast = (short) 2;
        i++;
        i += 2;
        if (b) {
            x = (i + 1);
        }
        Integer choice = b ? i : 3;
        list.add(3);
        for (int e : list) { }
        for (int e : array) { }
        for (Object e : ints) { }
        switch (c) {
            case 'a':
        }
        int unwrapped = (int) o;
        Object all = Arrays.asList(1, x, i);
        Supplier<Integer> one = () -> 1;
        Function<Integer, int[]> maker = int[]::new;
    }
}

class Numbers extends ArrayList<Integer> implements List<Integer>, Cloneable {
}

class Names extends Boxes<String> {
    int read() {
        return count;
    }
}
