package boxed_patterns;
public class Main { record R(int a) { } record L(long a, Object b) { } record Q(R r, boolean c) { } record C(char a, Integer b) { }
 static Object a(int v) { return switch (v) { case 1 -> "one"; case Integer i when i > 5 -> "I" + i; case Object o -> "O" + o; }; }
 static Object b(long v) { return switch (v) { case int i when i > 9 -> "i" + i; case Long l -> "L" + l.hashCode(); }; }
 static Object c(boolean v) { return switch (v) { case Boolean b -> b.toString(); }; }
 static Object d(Object o) { return switch (o) { case R(Integer i) when i > 5 -> "R" + i; case R(Number n) -> "N" + n.intValue(); case L(Long l, Integer i) -> "L" + l + i; case L(Comparable<?> l, var x) -> "C" + l + x; case Q(R(Object x), Boolean b) -> "Q" + x + b; case C(Character c, long l) -> "" + c + l; case C(Object c, var l) -> "c" + c; default -> "d"; }; }
 static Object e(double v) { return (v instanceof Double d ? "D" + d : "n") + (v instanceof Number) + (v instanceof Object o && o.equals(1.5)) + (new R(3) instanceof R(Integer i) && i == 3); }
 static Object f(Integer v) { return switch (v) { case long l -> "l" + l; }; } static Object g(Character v) { return switch (v) { case double d -> "d" + d; }; }
 static <X extends Integer> Object h(X v) { return v instanceof float f ? f : "n"; }
 public static void main(String[] x) { for (int i : new int[] { 1, 3, 9, 1 << 25 | 1 }) System.out.println(a(i) + " " + b(i) + " " + b((long) i << 32) + d(new R(i)) + d(new L(i, i)) + d(new L(i, "s")) + d(new Q(new R(i), i > 4)) + d(new C((char) i, i)) + d(new C('c', null)) + f(i) + h(i)); System.out.println("" + c(true) + c(false) + e(1.5) + e(2) + g('c')); for (Object o : new Object[] { null, "" }) try { System.out.println(d(o)); } catch (NullPointerException t) { System.out.println("npe"); } try { f(null); } catch (NullPointerException t) { System.out.println("npe"); } } }
