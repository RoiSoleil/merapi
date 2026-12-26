class Switches {
  enum E {
    A,
    B
  }

  sealed interface S permits P, Q {
  }

  record P(int a) implements S {
  }

  record Q(Object b, P c) implements S {
  }

  static void strings(String s) {
    switch
        (
          s
            .trim
              ()
        ) {
      case "a" -> strings("b");
      default -> {
      }
    }
    int v =
        switch (
          (
            s)) {
          case "a", "b" -> 1;
          case "c" -> {
            yield 2;
          }
          default -> 3;
        };
    if (
        switch (
          s) {
          case "a" -> true;
          default -> v > 1;
        }) {
      strings(s);
    }
  }

  static int enums(E e) {
    switch
        (
          e
        ) {
      case A:
        strings("a");
      default:
    }
    return
        switch (
          (
            E.values()
                [1])) {
          case A -> 1;
          case B -> 2;
        };
  }

  static Object patterns(Object o, S s) {
    switch
        (
          o
        ) {
      case String t when
          t.length() > 1 -> strings(t);
      case Q(var b, P(int a)) -> strings("q");
      default -> {
      }
    }
    int v =
        switch (
          (
            s)) {
          case P(int a) -> a;
          case Q q -> 2;
        };
    java.util.function.Function<Object, String> f =
        x ->
            id(
                "a")
              + x;
    return f;
  }

  static <T> T id(T t) {
    return t;
  }
}
