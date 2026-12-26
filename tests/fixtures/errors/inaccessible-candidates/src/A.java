import java.util.*;
class P { private P(int a) { } P(String b) { } protected P(long l, int k) { } private static void s(int a) { } static void s(String b) { } static void s(String b, int c) { }
  private void one(int a) { } private void two(int a) { } private void two(String s) { } void mix(int a, int b) { } private void mix(String s) { }
  private <T> void gen(T t, int k) { } <T> void gen(T t) { } }
class Q extends P { Q() { super("a"); } void z() { one(1); two("a"); s(1.0); mix(1); gen(1, "a", 2); super.two(1); } }
class A {
  Object a = Objects.requireNonNull(); Object h = new Hashtable("x"); Hashtable<String, String> h2 = new Hashtable<>("x");
  Object s = new String(new byte[0], 0, 1, "a", 2L);
  void m(StringBuilder b, StringBuffer c, Runnable r, P p, String s) {
    b.append("a", x -> x); c.append("a", 1); new Thread(r, 1, 2); new Thread(1); new Thread("a", "b"); b.append(); c.append(1, 2, 3, 4); b.insert("a");
    new P(1.0); new P(); P.s(1.0); P.s(); p.one("a"); p.one(1); p.two(1.0); p.mix(1); p.mix("a"); p.gen(); p.gen(1, "a");
    s.format(1); s.join(); s.valueOf(); s.repeat(); s.indexOf(); s.substring(); new Integer(); new ArrayList<>("a"); new HashMap<>(1, "a"); new Random("a"); new Date("a", 1);
    s.getBytes(1); s.length(1); s.equals(); s.lines(1); new Object(1); new StringBuilder(1, 2); new java.io.File(1); new Exception(1, 2); new Scanner(); Math.max(1); Integer.parseInt(1); List.of(1).add(); new Thread(1) { };
    b.setLength(); b.insert(1); b.compareTo(1); b.reverse(1); b.delete(1); b.toString(1); c.setLength("a"); c.toString(1);
  }
}
class R1 { private void a(int i) { } private void a(String s) { } private <T> void b(T t) { } private void b(int a, int b) { } private static <T> T c(List<T> l) { return null; } static <T> T c(T a, T b) { return a; }
  private void d(Runnable r) { } void d(int i) { } private R1(Runnable r) { } R1(int i, int j) { } private <T> R1(T t, T u, List<T> l) { } }
class R2 { void m(R1 r, List<String> l) { r.a(1); r.a("a"); r.a(1.0); r.b(1); r.b(1, 2); r.b(); R1.c(l); R1.c(1); r.d(() -> { }); r.d(x -> x); r.d("a"); new R1(() -> { }); new R1(1, 2, l); new R1(1, "a", l); new R1("a"); new R1(x -> x); } }
