public class Main {
  static class From<K> {
    class To<V> {}
  }

  static class Sub extends From<Long> {}

  static Object a() {
    return new From<Integer>() {}.new To<String>() {};
  }

  static Object b() {
    return new From<Integer>().new To<String>() {};
  }

  static Object c() {
    return new Sub().new To<Character>() {};
  }

  public static void main(String[] args) {
    System.out.println(a().getClass().getGenericSuperclass());
    System.out.println(b().getClass().getGenericSuperclass());
    System.out.println(c().getClass().getGenericSuperclass());
  }
}
