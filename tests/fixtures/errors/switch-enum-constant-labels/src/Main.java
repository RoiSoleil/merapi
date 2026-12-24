import static q.Alerts.*;
import static q.Other.UN;
import q.*;
class Main {
  static final Alerts L = FIRST;
  static <T extends Code> int a(T t) { return switch (t) { case THIRD -> 1; default -> 2; }; }
  static int b(Comparable<?> c) { return switch (c) { case UN -> 1; default -> 2; }; }
  static int c(Runnable c) { return switch (c) { case 1 -> 1; case "a" -> 3; default -> 2; }; }
  static int d(Object c) { return switch (c) { case 1 -> 1; case "a" -> 3; default -> 2; }; }
  static int e(Code c, String s, Alerts p) { return switch (c) { case s -> 1; case L -> 3; case p.THIRD -> 4; default -> 2; }; }
  static int f(Alerts c) { return switch (c) { case UN -> 1; case UN -> 3; case ALIAS -> 4; case L -> 5; default -> 2; }; }
  static int g(String c) { return switch (c) { case UN -> 1; case 1 -> 3; default -> 2; }; }
  static int h(int c) { return switch (c) { case UN -> 1; case "a" -> 3; case 1L -> 4; default -> 2; }; }
  static int i(Integer c) { return switch (c) { case UN -> 1; case "a" -> 3; case 1L -> 4; case 'c' -> 6; default -> 2; }; }
  static int j(Code c) { return switch (c) { case (FIRST) -> 1; case (Alerts.SECOND) -> 3; default -> 2; }; }
  static int k(Byte c) { return switch (c) { case 1 -> 1; case 300 -> 3; default -> 2; }; }
}
