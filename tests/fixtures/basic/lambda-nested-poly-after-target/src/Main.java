import java.util.Arrays;
import java.util.Comparator;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.SortedSet;
import java.util.TreeSet;
import java.util.function.Supplier;
import java.util.stream.Collectors;

public class Main {
  static <C> C id(Supplier<C> s) {
    return s.get();
  }

  static SortedSet<Class<? extends Number>> byName(Set<Class<? extends Number>> s) {
    return s.stream()
        .filter(c -> !c.isInterface())
        .collect(Collectors.toCollection(() -> new TreeSet<>(Comparator.comparing(Class::toString))));
  }

  public static void main(String[] args) {
    Set<Class<? extends Number>> s = new LinkedHashSet<>(Arrays.asList(Long.class, Integer.class, Double.class));
    System.out.println(byName(s));
    TreeSet<List<Integer>> bySize = id(() -> new TreeSet<>(Comparator.comparing(List::size)));
    bySize.add(Arrays.asList(1, 2, 3));
    bySize.add(Arrays.asList(4));
    System.out.println(bySize);
    TreeSet<String> byLength = id(() -> new TreeSet<>(Comparator.comparing(x -> x.length())));
    byLength.add("ccc");
    byLength.add("a");
    System.out.println(byLength);
  }
}
