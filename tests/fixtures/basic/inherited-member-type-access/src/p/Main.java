package p;

import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Map.Entry;
import java.util.concurrent.CompletableFuture;
import t.Timeout;
import t.TimerTask;

public class Main<V> extends CompletableFuture<V> {
    static final class Task implements TimerTask {
        @Override
        public void run(Timeout timeout) {
            System.out.println("run " + timeout.id());
        }
    }

    final Map<String, Integer> cache = new LinkedHashMap<String, Integer>(16, 0.75f, true) {
        @Override
        protected boolean removeEldestEntry(Entry<String, Integer> eldest) {
            return size() > 3;
        }
    };

    public static class Node extends LinkedHashMap<String, Object> implements Comparable<Node> {
        Node(String name) {
            put("name", name);
        }

        @Override
        public int compareTo(Node o) {
            return ((String) get("name")).compareTo((String) o.get("name"));
        }

        Node copy() {
            return new Node((String) get("name"));
        }
    }

    public static void main(String[] args) throws Exception {
        Main<String> m = new Main<>();
        for (int i = 0; i < 6; i++) {
            m.cache.put("k" + i, i);
        }
        System.out.println(m.cache.keySet());
        TimerTask task = new Task();
        task.run(() -> "t1");
        Node a = new Node("a");
        System.out.println(a.compareTo(new Node("b")) + " " + a.copy().get("name"));
    }
}
