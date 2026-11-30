import java.util.Arrays;
import java.util.List;

class T {
  static class Base {}

  List<String> names(Class<Base> c) {
    return null;
  }

  void erased(Class[] raw) {
    String first = Arrays.stream(raw).map(this::names).findFirst().get().get(0);
  }
}
