import java.util.*;

public class V {
    static List<? extends Number> nums() { return List.of(1, 2.5); }
    public static void main(String[] args) {
        var it = nums().iterator();
        var first = it.next();
        var anon = new Object() { int hidden = 42; };
        var list = new ArrayList<Map.Entry<String, Integer>>();
        list.add(Map.entry("k", 1));
        for (var e : list) System.out.println(e.getKey() + e.getValue());
        var mixed = List.of(1, "a");
        var copy = new ArrayList<>(nums());
        System.out.println(first + " " + anon.hidden + " " + mixed + " " + copy.size() + " " + it.hasNext());
    }
}
