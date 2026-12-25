package boxed_boolean_grouped;
public class Main { record R(Boolean a) {}
 static Object z(Object o) { return switch (o) { case R(boolean x) -> "boolean" + x; default -> "d"; }; }
 static Object y(Object o) { return switch (o) { case R(boolean x) when x == x -> "boolean" + x; case R(var x) -> "v" + x; default -> "d"; }; }
 static Object x(Boolean o) { return switch (o) {  case Boolean x -> "s" + x; }; }
 static void p(java.util.function.Supplier<Object> s) { try { System.out.print(s.get() + " "); } catch (Throwable t) { System.out.print(t.getClass().getSimpleName() + " "); } }
 public static void main(String[] a) { p(() -> z(new R((Boolean) (true)))); p(() -> y(new R((Boolean) (true)))); p(() -> x((Boolean) (true))); p(() -> z(new R((Boolean) (false)))); p(() -> y(new R((Boolean) (false)))); p(() -> x((Boolean) (false))); p(() -> z(new R((Boolean) (null)))); p(() -> y(new R((Boolean) (null)))); p(() -> x((Boolean) (null))); System.out.println(); } }
