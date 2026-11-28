import java.util.ArrayList;
import java.util.Collections;
import java.util.Date;
import java.util.List;

class Base<T> {
    final T value;

    Base(T value) {
        this.value = value;
    }
}

class Sub extends Base<List<String>> {
    Sub() {
        super(Collections.emptyList());
    }

    Sub(List<String> l) {
        this();
    }
}

class Cell<T> {
    T v;

    T get() {
        return v;
    }
}

interface Named {
    String name();

    default int size(int extra) {
        return extra;
    }
}

class Thing implements CharSequence, Named {
    public int length() {
        return 5;
    }

    public char charAt(int i) {
        return 't';
    }

    public CharSequence subSequence(int a, int b) {
        return "th";
    }

    public String name() {
        return "thing";
    }

    public String toString() {
        return "Thing";
    }
}

class Legacy {
    @Deprecated
    static int old() {
        return new Date(100, 0, 1).getYear();
    }
}

public class Main {
    static <T extends Object & CharSequence> int firstLength(List<T> l) {
        return l.get(0).length();
    }

    static <T extends CharSequence & Named> String both(T t) {
        return t.name() + t.length() + t.size(1);
    }

    @SuppressWarnings("unchecked")
    static void pollute(Cell<String> cell, List<String> out) {
        ((Cell) cell).v = 42;
        try {
            out.add(cell.get());
            System.out.println("no cast");
        } catch (ClassCastException e) {
            System.out.println("cast");
        }
        Object o = cell.get();
        System.out.println(o);
    }

    public static void main(String[] args) {
        System.out.println(new Sub().value.size());
        System.out.println(new Sub(null).value.isEmpty());
        boolean b = args.length == 0;
        System.out.println((b ? new StringBuilder("xy") : "abc").length());
        List<String> words = new ArrayList<>();
        words.add("four");
        System.out.println(firstLength(words));
        System.out.println(both(new Thing()));
        pollute(new Cell<String>(), new ArrayList<String>());
        System.out.println(Legacy.old());
    }
}
