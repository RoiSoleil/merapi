import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.List;
import java.util.Objects;
import java.util.function.Function;

public class Main {
  interface R<T> {
    T value();
  }

  interface Reg {
    String name();
  }

  interface Provider {
    R<?> get(Reg r);
  }

  final List<Reg> regs = new ArrayList<>();
  final Comparator<Object> cmp = Comparator.comparing(Object::toString);

  R<?> pick(final Provider provider) {
    return regs.stream().map(provider::get).filter(Objects::nonNull).min(cmp).orElse(null);
  }

  static Object firstValue(List<? extends R<?>> rs) {
    Function<R<?>, Object> f = R::value;
    return rs.stream().map(R::value).map(f::apply).findFirst().orElse(null);
  }

  public static void main(String[] args) {
    Main m = new Main();
    m.regs.add(() -> "b");
    m.regs.add(() -> "a");
    R<?> r = m.pick(reg -> new R<String>() {
      public String value() {
        return reg.name();
      }

      public String toString() {
        return reg.name();
      }
    });
    System.out.println(r.value());
    R<Integer> one = () -> 1;
    System.out.println(firstValue(Arrays.asList(one)));
  }
}
