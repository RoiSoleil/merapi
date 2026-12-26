class Conditionals {
  static int size(boolean a, boolean b, Object o) {
    int s =
      (a
        || b)
        ? 2
        : 1;
    int t = 0;
    t = (o.hashCode() == 1
         || o.hashCode() == 2)
      ? 2
      : 1;
    t = (o.hashCode() == 1
         || a)
      ? o.hashCode()
      : 1;
    int u =
        (a && b)
        ? 2
        : 1;
    return s;
  }

  static final String R = "r";
  String f(boolean a) {
    return a
      ? "x"
        + " y"
      : R;
  }
  String g(boolean a) {
    return a
      ? R
      : "x"
        + " y";
  }

  static final int K = 2;

  int parenthesized(boolean a, int i, Integer boxed, int[] array) {
    int r = (
        (
          i == 1))
      ? (
          i + 1)
      : (
          (
            K));
    r += (
        a)
      ? (
          size(a, a, boxed))
      : (
          boxed);
    r += (
        !a)
      ? (
          array[0])
      : (
          (int)
            boxed);
    return r;
  }

  Object results(boolean a, String s) {
    Object o = a
      ? (
          s + 1)
      : (
          "x"
            + "y");
    String t = a
      ? (
          s.trim())
      : (
          switch (
            s) {
            case "a" -> "b";
            default -> s;
          });
    return a
      ? (
          t)
      : (
          (
            o));
  }

  static int switches(int x, Thread.State e, Object o) {
    int a = x > 1 ? 5 : (
        switch (e) {
          case NEW -> 1;
          default -> 3;
        });
    int b = x > 2 ? (
        switch (x) {
          case 1 -> 1;
          default -> 3;
        }) : (
        switch (o) {
          case String s -> 1;
          default -> 3;
        });
    return x > 3 ? (
        switch (e) {
          case Thread.State t when x > 7 -> 1;
          default -> 3;
        }) : a + b;
  }
}
