import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

class U {
    static class W<T> implements Comparable<W<T>> {
        public int compareTo(W<T> o) {
            return 0;
        }
    }

    static class Raw implements Comparable {
        public int compareTo(Object o) {
            return 0;
        }
    }

    static <T extends Comparable<? super T>> T max(List<T> list) {
        return list.get(0);
    }

    void sorts(List<W> raw, List<W<String>> typed, List<Raw> raws, List<String> strings) {
        Collections.sort(raw);
        Collections.sort(typed);
        Collections.sort(raws);
        Collections.sort(strings);
        W first = max(raw);
        Raw r = max(raws);
        String s = max(strings);
        List<W> copy = new ArrayList<>(raw);
        Collections.sort(copy);
    }
}
