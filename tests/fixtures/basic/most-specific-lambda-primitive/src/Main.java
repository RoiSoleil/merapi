import java.util.concurrent.locks.Lock;
import java.util.concurrent.locks.ReentrantLock;
import java.util.function.BooleanSupplier;
import java.util.function.DoubleSupplier;
import java.util.function.IntSupplier;
import java.util.function.LongSupplier;
import java.util.function.Supplier;
import java.util.function.ToIntFunction;
import java.util.function.Function;

public class Main {
  interface Timer {
    default <T> T record(Supplier<T> f) {
      System.out.println("supplier");
      return f.get();
    }

    default boolean record(BooleanSupplier f) {
      System.out.println("boolean");
      return f.getAsBoolean();
    }

    default int record(IntSupplier f) {
      System.out.println("int");
      return f.getAsInt();
    }

    default long record(LongSupplier f) {
      System.out.println("long");
      return f.getAsLong();
    }

    default double record(DoubleSupplier f) {
      System.out.println("double");
      return f.getAsDouble();
    }

    default void record(Runnable f) {
      System.out.println("runnable");
      f.run();
    }
  }

  static boolean synchronize(Lock lock, BooleanSupplier supplier) {
    System.out.println("sync boolean");
    return supplier.getAsBoolean();
  }

  static int synchronize(Lock lock, IntSupplier supplier) {
    System.out.println("sync int");
    return supplier.getAsInt();
  }

  static void synchronize(Lock lock, Runnable action) {
    System.out.println("sync runnable");
    action.run();
  }

  static <T> T synchronize(Lock lock, Supplier<T> supplier) {
    System.out.println("sync supplier");
    return supplier.get();
  }

  static <T> String apply(Function<String, T> f) {
    return "function";
  }

  static String apply(ToIntFunction<String> f) {
    return "toInt";
  }

  interface IntMaker {
    ToIntFunction<String> make();
  }

  interface BoxMaker {
    Function<String, Integer> make();
  }

  static String nest(IntMaker m) {
    return "int maker " + m.make().applyAsInt("abc");
  }

  static String nest(BoxMaker m) {
    return "box maker";
  }

  static long size() {
    return 3L;
  }

  static <T> T id(T t) {
    return t;
  }

  static int length(String s) {
    return s.length();
  }

  public static void main(String[] args) {
    Timer t = new Timer() {};
    long a = t.record(() -> size());
    int b = t.record(() -> 1);
    double c = t.record(() -> 2.0);
    Long d = t.record(() -> id(4L));
    t.record(() -> System.out.println("run"));
    System.out.println(a + " " + b + " " + c + " " + d);
    Lock lock = new ReentrantLock();
    boolean e = synchronize(lock, () -> {
      lock.toString();
      return true;
    });
    System.out.println(e);
    System.out.println(apply((String s) -> s.length()));
    System.out.println(apply(Main::length));
    System.out.println(apply(e ? (String s) -> s.length() : Main::length));
    System.out.println(nest(() -> e ? (String s) -> s.length() : (Main::length)));
    System.out.println(nest(() -> (String s) -> 7));
  }
}
