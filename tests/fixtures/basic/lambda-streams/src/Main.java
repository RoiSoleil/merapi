import java.util.*;
import java.util.function.*;
import java.util.stream.*;

public class Main {

    public static void main(String[] args) {
        List<String> words = Arrays.asList("banana", "apple", "cherry", "apple", "date", "banana", "apple");
        Map<String, Long> counts = words.stream()
            .collect(Collectors.groupingBy(Function.identity(), TreeMap::new, Collectors.counting()));
        System.out.println(counts);
        List<Integer> lens = words.stream().map(String::length).filter(n -> n > 4).collect(Collectors.toList());
        System.out.println(lens);
        Map<Integer, List<String>> byLen = new HashMap<>();
        for (String w : words) {
            byLen.computeIfAbsent(w.length(), k -> new ArrayList<>()).add(w);
        }
        System.out.println(new TreeMap<>(byLen));
        List<String> sorted = new ArrayList<>(words);
        sorted.sort(Comparator.comparing(String::length).thenComparing(Comparator.reverseOrder()));
        System.out.println(sorted);
        int sum = words.stream().mapToInt(String::length).sum();
        System.out.println(sum);
        String joined = words.stream().distinct().sorted().collect(Collectors.joining(", ", "[", "]"));
        System.out.println(joined);
        Optional<String> longest = words.stream().max(Comparator.comparingInt(String::length));
        System.out.println(longest.orElse("none"));
        List<String> upper = words.stream().map(s -> s.toUpperCase()).limit(3).toList();
        System.out.println(upper);
        Map<Boolean, List<String>> parts = words.stream().collect(Collectors.partitioningBy(s -> s.length() > 5));
        System.out.println(parts);
        System.out.println(IntStream.rangeClosed(1, 5).map(i -> i * i).boxed().collect(Collectors.toList()));
        Map<String, Integer> m = words.stream().distinct().collect(Collectors.toMap(w -> w, w -> w.length()));
        System.out.println(new TreeMap<>(m));
        Supplier<Map<String, List<Integer>>> sup = HashMap::new;
        Map<String, List<Integer>> mm = sup.get();
        mm.computeIfAbsent("a", k -> new ArrayList<>()).add(1);
        System.out.println(mm);
        words.forEach(w -> { if (w.startsWith("a")) System.out.print(w + " "); });
        System.out.println();
        BinaryOperator<Integer> add = Integer::sum;
        System.out.println(Stream.of(1, 2, 3, 4).reduce(0, add));
        System.out.println(Stream.of(1, 2, 3, 4).reduce(0, (a, b) -> a + b));
        double avg = words.stream().collect(Collectors.averagingInt(String::length));
        System.out.println(avg);
        List<List<Integer>> nested = List.of(List.of(1, 2), List.of(3));
        System.out.println(nested.stream().flatMap(List::stream).map(x -> x * 10).collect(Collectors.toList()));
        Function<Integer, Function<Integer, Integer>> adder = a -> b -> a + b;
        System.out.println(adder.apply(3).apply(4));
        Runnable r = () -> {};
        r.run();
        java.util.concurrent.Callable<String> c = () -> "x";
    }

}
