import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.invoke.VarHandle;

public class Main {
  volatile Object ref;
  volatile int count;

  static final VarHandle REF;
  static final VarHandle COUNT;

  static {
    try {
      MethodHandles.Lookup l = MethodHandles.lookup();
      REF = l.findVarHandle(Main.class, "ref", Object.class);
      COUNT = l.findVarHandle(Main.class, "count", int.class);
    } catch (ReflectiveOperationException e) {
      throw new ExceptionInInitializerError(e);
    }
  }

  static String concat(String a, int b) {
    return a + b;
  }

  static int twice(int x) {
    return 2 * x;
  }

  static void hello(Object o) {
    System.out.println("hello " + o);
  }

  public static void main(String[] args) throws Throwable {
    MethodHandles.Lookup l = MethodHandles.lookup();
    MethodHandle concat =
        l.findStatic(Main.class, "concat", MethodType.methodType(String.class, String.class, int.class));
    MethodHandle twice = l.findStatic(Main.class, "twice", MethodType.methodType(int.class, int.class));
    MethodHandle hello = l.findStatic(Main.class, "hello", MethodType.methodType(void.class, Object.class));
    String s = (String) concat.invokeExact("a", 1);
    System.out.println(s);
    int t = (int) twice.invokeExact(21);
    System.out.println(t);
    Object o = concat.invoke("b", 2);
    System.out.println(o);
    System.out.println((String) (concat.invoke("c", 3)));
    hello.invokeExact((Object) "world");
    hello.invoke((Object) null);
    Main m = new Main();
    REF.set(m, "x");
    System.out.println(REF.compareAndSet(m, "x", "y") + " " + m.ref);
    System.out.println((String) REF.get(m));
    COUNT.set(m, 5);
    System.out.println((int) COUNT.getAndAdd(m, 3) + " " + m.count);
    REF.setVolatile(m, null);
    System.out.println(REF.get(m));
  }
}
