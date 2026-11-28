import java.util.*;
import java.util.concurrent.*;
import java.util.function.*;
import java.util.stream.*;

public class Main {
    static void over(Runnable r) { System.out.println("runnable"); }
    static void over(Callable<String> c) { System.out.println("callable"); }
    static void num(IntSupplier s) { System.out.println("int " + s.getAsInt()); }
    static void num(LongSupplier s) { System.out.println("long " + s.getAsLong()); }
    static void fn(Function<String, Integer> f) { System.out.println("fn " + f.apply("abc")); }
    static void fn(ToIntFunction<String> f) { System.out.println("toInt " + f.applyAsInt("abcd")); }
    static <T, R> List<R> mapAll(List<T> in, Function<? super T, ? extends R> f) {
        List<R> out = new ArrayList<>();
        for (T t : in) out.add(f.apply(t));
        return out;
    }
    static <T> T pick(Supplier<T> a) { return a.get(); }
    static String name(Object o) { return o.getClass().getSimpleName(); }

    public static void main(String[] args) throws Exception {
        over(() -> {});
        over(() -> "s");
        num(() -> 1);
        fn((String s) -> s.length());
        Map<String, Integer> m = new TreeMap<>();
        for (String w : "a b a c b a".split(" ")) m.merge(w, 1, Integer::sum);
        System.out.println(m);
        System.out.println(m.entrySet().stream().sorted(Map.Entry.comparingByValue()).map(Map.Entry::getKey).collect(Collectors.toList()));
        Map<String, Integer> copy = m.entrySet().stream().collect(Collectors.toMap(Map.Entry::getKey, Map.Entry::getValue));
        System.out.println(new TreeMap<>(copy));
        List<String> names = new ArrayList<>(List.of("bob", "Alice", "carol", ""));
        names.removeIf(String::isEmpty);
        names.sort(Comparator.comparing(Function.identity(), String.CASE_INSENSITIVE_ORDER));
        System.out.println(names);
        Integer[] arr = {3, 1, 2};
        Arrays.sort(arr, (a, b) -> b - a);
        System.out.println(Arrays.toString(arr));
        IntStream.range(0, 3).forEach(i -> System.out.print(i));
        System.out.println();
        System.out.println(Optional.of("x").map(s -> s + "!").orElseGet(() -> "none"));
        System.out.println(CompletableFuture.supplyAsync(() -> 20).thenApply(x -> x + 1).get());
        System.out.println(mapAll(List.of(1, 2, 3), x -> "n" + x));
        System.out.println(mapAll(List.of("a", "bb"), String::length));
        System.out.println(pick(ArrayList::new).size());
        Supplier<List<String>> el = Collections::emptyList;
        System.out.println(el.get());
        Function<Object, String> nm = Main::name;
        System.out.println(nm.apply(1L));
        System.out.println(Stream.of("x", "y").map(String::toUpperCase).reduce("", String::concat));
        System.out.println(Stream.generate(() -> "g").limit(2).collect(Collectors.toList()));
        Map<Boolean, Long> parity = IntStream.rangeClosed(1, 7).boxed().collect(Collectors.groupingBy(i -> i % 2 == 0, Collectors.counting()));
        System.out.println(parity);
        TreeMap<Integer, List<String>> byLen = names.stream().collect(Collectors.groupingBy(String::length, TreeMap::new, Collectors.toList()));
        System.out.println(byLen);
        BiFunction<Integer, Integer, Integer> bf = Math::max;
        System.out.println(bf.andThen(x -> x * 2).apply(3, 4));
        Predicate<String> p = String::isEmpty;
        System.out.println(p.negate().or(s -> s.length() > 3).test("ab"));
        Function<Integer, Integer> inc = x -> x + 1;
        System.out.println(inc.compose((Integer x) -> x * 10).apply(2));
        ConcurrentHashMap<String, List<Integer>> chm = new ConcurrentHashMap<>();
        chm.computeIfAbsent("k", k -> new ArrayList<>()).add(5);
        System.out.println(chm);
        List<int[]> pairs = IntStream.range(0, 2).boxed().flatMap(i -> IntStream.range(0, 2).mapToObj(j -> new int[] {i, j})).collect(Collectors.toList());
        System.out.println(pairs.size());
        double total = Stream.of(1.5, 2.5).mapToDouble(Double::doubleValue).sum();
        System.out.println(total);
        String[] parts = Stream.of("q", "r").toArray(String[]::new);
        System.out.println(String.join("+", parts));
        System.out.println(Stream.of("b", "a").sorted(Comparator.reverseOrder()).findFirst().get());
        System.out.println(Stream.of(5, 3, 9).max(Integer::compare).get());
        List<Supplier<Integer>> sups = new ArrayList<>();
        for (int i = 0; i < 3; i++) { final int v = i; sups.add(() -> v * v); }
        System.out.println(sups.stream().map(Supplier::get).collect(Collectors.toList()));
    }
}
