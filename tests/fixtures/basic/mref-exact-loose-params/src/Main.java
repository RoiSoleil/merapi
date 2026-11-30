import java.util.Optional;
import java.util.function.BiFunction;
import java.util.function.BinaryOperator;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
  interface Reducer<T> extends BinaryOperator<T> {}

  interface Combiner<M> {
    M combine(M a, M b);
  }

  static <T> T id(T t) {
    return t;
  }

  static int inc(int i) {
    return i + 1;
  }

  static Optional<Reducer<Integer>> reducer() {
    return Optional.of(Integer::sum);
  }

  static Optional<Combiner<Integer>> combiner() {
    return Optional.of(Integer::max);
  }

  public static void main(String[] args) {
    System.out.println(reducer().get().apply(1, 2));
    System.out.println(combiner().get().combine(3, 4));
    BinaryOperator<Integer> op = id(Integer::sum);
    Function<Integer, Integer> f = id(Main::inc);
    BiFunction<String, Integer, Character> at = id(String::charAt);
    Supplier<Long> s = id(System::nanoTime);
    System.out.println(op.apply(5, 6) + " " + f.apply(7) + " " + at.apply("abc", 1) + " " + (s.get() > 0));
  }
}
