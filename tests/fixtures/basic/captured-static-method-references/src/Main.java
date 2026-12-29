import java.util.*;
import java.util.function.*;
interface Nm { String name(); }
interface Ot { default int o() { return 3; } }
class Box<T extends Object & Comparable<T> & Nm> { List<T> l; T t; Box(List<T> l) { this.l = l; t = l.get(0); } void each(Consumer<? super T> c) { l.forEach(c); } void two(BiConsumer<? super T, ? super T> c) { c.accept(t, t); } }
public class Main {
  static class V implements Nm, Ot, Comparable<V> { public String name() { return "a"; } public int compareTo(V v) { return 0; } String in(Nm n) { return "in" + n.name(); } }
  static class H { H(Nm n) { System.out.println("H" + n.name()); } }
  static String st(Nm n) { return "s" + n.name(); }
  static <N extends Nm> String gen(N n) { return "g" + n.name(); }
  static <N extends Comparable<?> & Nm> void gen2(N n, Nm m) { System.out.println("2" + n.name() + m.name()); }
  static void two(Nm a, Object b) { System.out.println(a.name() + (b != null)); }
  static void va(Nm... a) { System.out.println(a.length + a[0].name()); }
  static void va2(Nm b, Object... a) { System.out.println(a.length + b.name()); }
  static void obj(Object o) { System.out.println(o != null); }
  static void cmp(Comparable<?> o) { System.out.println(o != null); }
  public static void main(String[] a) {
    Box<?> b = new Box<>(List.of(new V())); V v = new V(); Main s = new Main();
    System.out.println(b.l.stream().map(Main::st).toList());
    System.out.println(b.l.stream().map(Main::gen).toList());
    System.out.println(b.l.stream().map(v::in).toList());
    System.out.println(b.l.stream().map(Nm::name).toList());
    b.l.stream().map(H::new).count(); b.l.stream().map(H::new).forEach(Main::obj);
    b.two(Main::two); b.two(Main::gen2); q(b); Generic.main(a);
  }
  static <Q extends Object & Comparable<Q> & Nm> void q(Box<Q> b) { b.l.forEach(Main::st); b.two(Main::two); w(b); }
  static void w(Box<? extends Nm> b) { b.each(Main::st); }
}
