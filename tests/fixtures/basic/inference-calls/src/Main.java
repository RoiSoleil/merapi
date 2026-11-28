import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;

public class Main {
    static <T> T firstOr(List<T> list, T fallback) {
        return list.isEmpty() ? fallback : list.get(0);
    }

    static <K, V> Map<V, K> invert(Map<K, V> m) {
        Map<V, K> out = new HashMap<>();
        for (Map.Entry<K, V> e : m.entrySet()) {
            out.put(e.getValue(), e.getKey());
        }
        return out;
    }

    static int total(List<Integer> xs) {
        int s = 0;
        for (int x : xs) {
            s += x;
        }
        return s;
    }

    public static void main(String[] args) {
        List<Integer> nums = Arrays.asList(3, 1, 2);
        System.out.println(nums);
        List<String> words = new ArrayList<>();
        words.add("pear");
        words.add("apple");
        Collections.sort(words);
        System.out.println(words);
        System.out.println(Collections.max(nums) + Collections.min(nums));
        String s = Objects.requireNonNull("x");
        System.out.println(s.length());
        List<String> empty = Collections.emptyList();
        System.out.println(empty.size());
        System.out.println(total(Collections.emptyList()));
        List<String> listOf = List.of("a", "b", "c");
        System.out.println(listOf.get(2));
        Map<String, Integer> m = Map.of("one", 1);
        System.out.println(invert(m));
        Optional<String> o = Optional.of("opt");
        System.out.println(o.get() + o.isPresent());
        System.out.println(firstOr(words, "none"));
        System.out.println(firstOr(new ArrayList<String>(), "none"));
        String[] arr = words.toArray(new String[0]);
        System.out.println(arr.length);
        Map<String, List<Integer>> groups = new HashMap<>();
        groups.put("g", new ArrayList<>(nums));
        System.out.println(groups.get("g").size());
        List<List<String>> nested = Arrays.asList(Arrays.asList("x"), Collections.emptyList());
        System.out.println(nested.size());
        int max = Collections.max(Arrays.asList(4, 9, 2));
        System.out.println(max);
        System.out.println(String.valueOf(Collections.singletonList(5).get(0)));
    }
}
