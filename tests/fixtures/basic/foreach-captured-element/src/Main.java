import java.util.ArrayList;
import java.util.EnumSet;
import java.util.List;

public class Main {
  enum Color {
    RED,
    GREEN,
    BLUE
  }

  static Enum<?> byOrdinal(EnumSet<?> es, int ordinal) {
    for (Enum<?> e : es) {
      if (e.ordinal() == ordinal) {
        return e;
      }
    }
    return null;
  }

  static int sumOrdinals(EnumSet<?> es) {
    int sum = 0;
    for (var e : es) {
      sum += e.ordinal();
    }
    return sum;
  }

  static int total(List<? extends Number> ns) {
    int t = 0;
    for (Number n : ns) {
      t += n.intValue();
    }
    for (var n : ns) {
      t += n.intValue();
    }
    return t;
  }

  public static void main(String[] args) {
    EnumSet<Color> all = EnumSet.allOf(Color.class);
    System.out.println(byOrdinal(all, 1));
    System.out.println(sumOrdinals(all));
    List<Integer> is = new ArrayList<>();
    is.add(3);
    is.add(4);
    System.out.println(total(is));
  }
}
