import java.util.ArrayList;
import java.util.List;

class Cell<T> {
    T value;

    Cell(T value) {
        this.value = value;
    }

    T get() {
        return value;
    }

    void put(T value) {
        this.value = value;
    }
}

public class Main {
    static int size(List<String> list) {
        return list.size();
    }

    @SuppressWarnings("unchecked")
    static void quiet(List raw) {
        raw.add("quiet");
    }

    public static void main(String[] args) {
        List raw = new ArrayList();
        raw.add("one");
        raw.add(2);
        Object first = raw.get(0);
        System.out.println(first);
        List<String> typed = raw;
        System.out.println(typed.size());
        System.out.println(size(raw));
        Cell cell = new Cell("x");
        cell.put("y");
        cell.value = "z";
        System.out.println(cell.get());
        Object o = typed;
        List<String> back = (List<String>) o;
        System.out.println(back.get(0));
        quiet(raw);
        System.out.println(raw.size());
        Cell<Integer> ci = new Cell<Integer>(3);
        System.out.println(ci.get() + 1);
    }
}
