import java.util.*;
public class U {
    record P(int x, int y) {}
    public static void main(String[] args) {
        Map<String,Integer> m = new HashMap<>();
        m.computeIfAbsent("a", _ -> 1);
        m.compute("a", (_, v) -> v + 1);
        Object o = new P(1, 2);
        if (o instanceof P(int x, _)) System.out.println(x);
        switch (o) { case P(_, int y) -> System.out.println(y); default -> {} }
        try { throw new RuntimeException(); } catch (RuntimeException _) { System.out.println("c"); }
        for (var _ : List.of(1, 2)) System.out.println("l");
        int _ = 5;
        System.out.println(m);
    }
}
