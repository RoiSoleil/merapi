import java.util.Arrays;
import java.util.HashSet;
import java.util.Iterator;
import java.util.List;
import java.util.Set;

class T {
  static <V> V get(String key) {
    return null;
  }

  static String text() {
    return "";
  }

  Long binding(Object x) {
    Long l = x instanceof Integer i ? i : 0L;
    return l;
  }

  Integer narrowed(boolean c, List<String> s) {
    Integer i = c ? 1L : s.size();
    return i;
  }

  int stringBranch(boolean c) {
    return c ? "a" : 1;
  }

  void conditions(boolean c) {
    if (text()) {
    }
    while (c ? text() : get("x")) {
    }
    String s = get("k") ? text() : 1;
  }

  void cast() {
    Iterator<Integer> it = Arrays.asList((Object) 1, 2).iterator();
  }

  void switchArg(String type) {
    Set<String> allowed = new HashSet<>();
    allowed.addAll(switch (type) {
      case "a" -> Set.of(1);
      default -> Set.of();
    });
  }
}
