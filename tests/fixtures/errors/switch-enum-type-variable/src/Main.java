import q.*;
import java.util.*;
class Main {
  static int a(List<? extends Alerts> t) { switch (t.get(0)) { case THIRD: return 1; default: return 2; } }
  static int b(Class<? extends Alerts> t) { switch (t.getEnumConstants()[0]) { case THIRD: return 1; default: return 2; } }
  static <T extends Alerts> int c(List<T> t) { switch (t.get(0)) { case THIRD: return 1; default: return 2; } }
  static <T extends Alerts> int d(T t) { switch (t) { default: return 2; } }
  static <T extends Alerts> int e(T t) { return switch (t) { case Alerts a -> 2; }; }
  static <T extends Integer> int f(T t) { switch (t) { case 1: return 1; default: return 2; } }
  static <T extends String> int g(T t) { switch (t) { case "a": return 1; default: return 2; } }
  static int h(List<? extends Integer> t) { switch (t.get(0)) { case 1: return 1; default: return 2; } }
  static int i(List<? extends String> t) { switch (t.get(0)) { case "a": return 1; default: return 2; } }
}
