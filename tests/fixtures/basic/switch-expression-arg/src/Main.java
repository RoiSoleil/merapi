import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;

public class Main {
  static final Set<String> OBJECT = Set.of("properties");
  static final Set<String> STRING = Set.of("pattern");

  sealed interface Expr permits IsBlank, IsNumber, Other {}

  record IsBlank() implements Expr {}

  record IsNumber() implements Expr {}

  record Other() implements Expr {}

  enum Kind {
    BLANK,
    NUMBER
  }

  static <T> T first(List<T> l) {
    return l.get(0);
  }

  static Set<String> allowed(String type) {
    Set<String> allowed = new TreeSet<>(Set.of("type"));
    allowed.addAll(switch (type) {
      case "object" -> OBJECT;
      case "string" -> STRING;
      default -> Set.of();
    });
    return allowed;
  }

  static Map<String, Set<Kind>> kinds(String name, Expr expression) {
    Map<String, Set<Kind>> kinds = new HashMap<>();
    kinds.put(name, switch (expression) {
      case IsBlank ignored -> Set.of(Kind.BLANK);
      case IsNumber ignored -> Set.of(Kind.NUMBER);
      case Other o -> new HashSet<>();
    });
    return kinds;
  }

  static int size(int n) {
    return first(switch (n) {
      case 0 -> List.of(List.of());
      default -> {
        yield List.of(List.of("a", "b"));
      }
    }).size();
  }

  public static void main(String[] args) {
    System.out.println(allowed("object") + " " + allowed("string") + " " + allowed("other"));
    System.out.println(kinds("x", new IsBlank()) + " " + kinds("y", new Other()));
    System.out.println(size(0) + " " + size(1));
  }
}
