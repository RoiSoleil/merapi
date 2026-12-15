package pool;

import java.io.IOException;
import java.util.Map;

public enum Order {
    FIRST,
    SECOND;

    Map<String, Integer> counts;

    @Deprecated
    <T extends Comparable<T>> T max(T a, T b) throws IOException {
        if (a == null) {
            throw new IOException("null");
        }
        try {
            return a.compareTo(b) >= 0 ? a : b;
        } catch (ClassCastException e) {
            return a;
        }
    }

    int sum(Map<String, Integer> m) {
        int s = 0;
        for (Map.Entry<String, Integer> e : m.entrySet()) {
            s += e.getValue();
        }
        return s + Basic.Helper.SIZE;
    }
}
