import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class Main {
    public static void main(String[] args) {
        List<String> words = Arrays.asList("delta", "alpha", "charlie", "bravo", "alpha");
        List<String> sorted = words.stream().sorted().collect(Collectors.toList());
        System.out.println(sorted);
        Set<String> unique = new TreeSet<>(words.stream().distinct().collect(Collectors.toSet()));
        System.out.println(unique);
        String joined = words.stream().skip(1).limit(3).collect(Collectors.joining(", ", "[", "]"));
        System.out.println(joined);
        long count = Stream.of(1, 2, 3, 4).count();
        System.out.println(count);
        List<Integer> nums = Stream.of(5, 3, 8).sorted(Comparator.reverseOrder()).collect(Collectors.toList());
        System.out.println(nums);
        List<String> copy = new ArrayList<>(words);
        copy.sort(Comparator.naturalOrder());
        System.out.println(copy);
        Collections.sort(copy, Collections.reverseOrder());
        System.out.println(copy);
        Map<String, Integer> m = new TreeMap<>();
        m.put("b", 2);
        m.put("a", 1);
        List<Map.Entry<String, Integer>> entries = new ArrayList<>(m.entrySet());
        entries.sort(Map.Entry.comparingByKey());
        System.out.println(entries);
        Long total = Stream.of(1, 2, 3).collect(Collectors.counting());
        System.out.println(total);
        System.out.println(Stream.of("x", "y").collect(Collectors.toList()).size());
        System.out.println(Collections.unmodifiableList(sorted).get(0));
        System.out.println(Arrays.stream(new Integer[] {7, 1}).sorted().findFirst().get());
    }
}
