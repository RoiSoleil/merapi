import java.util.List;
import java.util.function.IntPredicate;
import java.util.function.Predicate;

public class Main {
  interface Edge {
    String type();
  }

  static <T> String check(T actual) {
    return "object " + actual;
  }

  static String check(String actual) {
    return "string " + actual;
  }

  static String check(CharSequence actual) {
    return "chars " + actual;
  }

  static String check(IntPredicate actual) {
    return "int predicate";
  }

  static <T> String check(Predicate<T> actual) {
    return "predicate";
  }

  public static void main(String[] args) {
    List<Object> rels = List.of((Edge) () -> "FRIEND", "other");
    for (Object rel : rels) {
      System.out.println(check(rel instanceof Edge edge ? edge.type() : null));
      System.out.println(check(!(rel instanceof Edge e) ? rel.toString().length() : e.type().length()));
    }
  }
}
