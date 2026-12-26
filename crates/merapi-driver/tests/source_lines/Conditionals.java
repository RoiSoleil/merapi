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
}
