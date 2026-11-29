import java.util.ArrayList;
import java.util.Arrays;
import java.util.Iterator;
import java.util.List;
import java.util.function.Function;

public class Main {
  static <F, T> Iterator<T> transform(Iterator<F> from, Function<? super F, ? extends T> f) {
    List<T> out = new ArrayList<>();
    while (from.hasNext()) {
      out.add(f.apply(from.next()));
    }
    return out.iterator();
  }

  static <T> Iterator<T> concat(Iterator<? extends Iterator<? extends T>> inputs) {
    List<T> out = new ArrayList<>();
    while (inputs.hasNext()) {
      Iterator<? extends T> it = inputs.next();
      while (it.hasNext()) {
        out.add(it.next());
      }
    }
    return out.iterator();
  }

  static <T> Iterator<T> flatten(Iterable<? extends Iterable<? extends T>> inputs) {
    return concat(transform(inputs.iterator(), Iterable::iterator));
  }

  public static void main(String[] args) {
    List<List<String>> lists = Arrays.asList(Arrays.asList("a", "b"), Arrays.asList("c"));
    Iterator<String> it = flatten(lists);
    StringBuilder sb = new StringBuilder();
    while (it.hasNext()) {
      sb.append(it.next());
    }
    System.out.println(sb);
  }
}
