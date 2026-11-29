import java.lang.reflect.Method;

public class Main {
  static class Mall<T> {
    class Shop<P> {}

    abstract class Retailer<P> extends Shop<P> {}
  }

  static class Outlet<T> extends Mall<T> {}

  static class From<K> {
    class To<V> {}
  }

  static class Sub<K> extends From<K> {}

  public Mall<String>.Shop<Integer> shop(Outlet<String>.Retailer<Integer> retailer) {
    return retailer;
  }

  public Sub<String>.To<Long> to() {
    return null;
  }

  public static void main(String[] args) throws Exception {
    for (Method m : Main.class.getDeclaredMethods()) {
      if (m.getName().equals("shop") || m.getName().equals("to")) {
        System.out.println(m.getName() + " " + m.toGenericString());
      }
    }
    Method shop = Main.class.getDeclaredMethod("shop", Mall.Retailer.class);
    System.out.println(shop.getGenericParameterTypes()[0].getTypeName());
    System.out.println(Main.class.getDeclaredMethod("to").getGenericReturnType().getTypeName());
  }
}
