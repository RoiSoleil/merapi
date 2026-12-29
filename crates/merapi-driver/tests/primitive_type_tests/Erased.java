package primitive;
import java.util.*;
import java.util.function.*;
public class Erased {
  static class Box<T> { T v; T[] vs; Box(T v) { this.v = v; } T get() { return v; } }
  static class N extends Box<Long> { N() { super(5L); } boolean t() { return v instanceof float i && i == 5; } boolean u() { return get() instanceof double; } boolean s() { return super.get() instanceof float j ? j == 5 : false; } }
  boolean f = new Box<>('c').get() instanceof int i && i == 'c';
  static boolean g = new Box<>(1.0f).v instanceof double;
  static <T extends Integer & Comparable<Integer>> boolean two(List<T> l) { return l.get(0) instanceof long x && x == 7; }
  static <T> boolean obj(List<T> l) { return l.get(0) instanceof int; }
  static boolean num(List<Number> l) { return l.get(0) instanceof int i && i == 7 | l.get(0) instanceof long; }
  static boolean objs(List<Object> l) { return l.get(0) instanceof int i && i == 7; }
  static boolean cmp(List<? extends Comparable<Integer>> l) { return l.get(0) instanceof int i && i == 7; }
  static boolean ser(List<java.io.Serializable> l) { return l.get(0) instanceof int; }
  static int loop(Iterator<Short> it) { int n = 0; while (it.hasNext() && it.next() instanceof int i) n += i; for (int k = 0; k < 2 && new Box<>((byte) k).get() instanceof int z; k++) n += z; do { n++; } while (!(new Box<>((byte) n).get() instanceof int q) || q < 0); return n; }
  static int neg(Box<Short> b) { if (!(b.get() instanceof int i) || i < 0) { return -1; } return i; }
  static boolean assign(Box<Short> b, Short s) { Short c; return (c = b.get()) instanceof int i && (b.v = s) instanceof int j && i != j && c != null; }
  static boolean arr(Box<Short> b) { return b.vs[0] instanceof int i && i == 3 && b.vs[0] instanceof int; }
  static String sw(Box<Long> b) { return b.get() instanceof float i ? "i" + i : b.get() instanceof double d ? "d" + d : "none"; }
  enum E { X { boolean t(List<Short> l) { return l.get(0) instanceof int i && i > 0; } }; abstract boolean t(List<Short> l); }
  public static void main(String[] a) {
    N n = new N(); System.out.println(n.t()); System.out.println(n.u()); System.out.println(n.s()); System.out.println(new Erased().f); System.out.println(g);
    List<Integer> l = List.of(7); System.out.println(two(l)); System.out.println(obj(l)); System.out.println(num(List.of(7))); System.out.println(objs(List.of(7))); System.out.println(cmp(l)); System.out.println(ser(List.of(7)));
    System.out.println(loop(List.of((short) 3, (short) 4).iterator())); System.out.println(neg(new Box<>((short) 9))); System.out.println(assign(new Box<>((short) 1), (short) 2));
    Box<Short> b = new Box<>((short) 1); b.vs = new Short[] {3}; System.out.println(arr(b)); System.out.println(sw(new Box<>(5L))); System.out.println(sw(new Box<>(1L << 40))); System.out.println(sw(new Box<>(Long.MAX_VALUE)));
    System.out.println(E.X.t(List.of((short) 1)));
    Function<Box<Short>, Boolean> f = x -> x.get() instanceof int; Predicate<Box<Short>> p = x -> { if (x.v instanceof int i) return i == 1; return false; }; System.out.println(f.apply(b)); System.out.println(p.test(b));
    try { Box r = new Box<>("s"); System.out.println(((Box<Short>) r).get() instanceof int); } catch (ClassCastException e) { System.out.println("cce"); }
  }
}
