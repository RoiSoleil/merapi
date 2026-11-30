public class Main {
  static String check(Object expected, Object actual) {
    return "objects " + expected + " " + actual;
  }

  static String check(long expected, long actual) {
    return "longs";
  }

  static String check(double expected, double actual) {
    return "doubles";
  }

  static String kind(Object o) {
    return "object " + o.getClass().getSimpleName();
  }

  static String kind(Integer i) {
    return "integer";
  }

  static String kind(Number n) {
    return "number " + n.getClass().getSimpleName();
  }

  public static void main(String[] args) {
    float f = 0.5f;
    System.out.println(check(f, (Object) 0.01f));
    System.out.println(check(1.0f, (Object) 2));
    System.out.println(kind((Object) 3));
    System.out.println(kind((Number) 4));
    System.out.println(kind((Integer) 5));
    Object o = (Object) 'c';
    Comparable<Integer> c = (Comparable<Integer>) 6;
    System.out.println(o + " " + c.compareTo(6) + " " + ((Object) 7L).equals(7L));
  }
}
