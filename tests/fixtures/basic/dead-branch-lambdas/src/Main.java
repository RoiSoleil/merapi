import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;

public class Main {
    static final boolean DEBUG = false;
    static final List<String> ITEMS = List.of("a", "b");

    static String run() {
        StringBuilder out = new StringBuilder();
        if (DEBUG) {
            AtomicInteger i = new AtomicInteger(1);
            ITEMS.forEach(e -> out.append(i.getAndIncrement()));
        }
        ITEMS.forEach(e -> out.append(e));
        if (false) {
            ITEMS.forEach(e -> out.append('x'));
        }
        if (true) {
            ITEMS.forEach(e -> out.append('y'));
        } else {
            ITEMS.forEach(e -> out.append('z'));
        }
        boolean b = false && ITEMS.stream().anyMatch(e -> e.equals("q"));
        boolean c = true || ITEMS.stream().anyMatch(e -> e.equals("q"));
        Runnable r = false ? () -> out.append('t') : () -> out.append('T');
        r.run();
        out.append(b).append(c);
        return out.toString();
    }

    public static void main(String[] args) {
        System.out.println(run());
    }
}
