import java.util.function.*;
class Generic {
  static abstract class K { String name() { return "a"; } }
  interface I { }
  static class V extends K implements I, Comparable<V> { public int compareTo(V v) { return 0; } }
  static class Box<T extends K & Comparable<T>> { T t; Box(T t) { this.t = t; } void each(Consumer<? super T> c) { c.accept(t); } }
  static <N extends Comparable<?>> void gen(N n) { System.out.println(n != null); }
  static <N extends Object & Comparable<?>> void gen2(N n) { System.out.println(n != null); }
  static <N> void gen3(N n) { System.out.println(n != null); }
  <N extends Comparable<?>> void inst(N n) { System.out.println(n != null); }
  static <Q extends K & Comparable<Q>> void q(Box<Q> b) { b.each(Generic::gen); b.each(Generic::gen2); b.each(Generic::gen3); b.each(new Generic()::inst); }
  static void c(Box<?> b) { b.each(Generic::gen); b.each(Generic::gen2); b.each(Generic::gen3); b.each(new Generic()::inst); }
  public static void main(String[] a) { Box<V> b = new Box<>(new V()); q(b); c(b); }
}
