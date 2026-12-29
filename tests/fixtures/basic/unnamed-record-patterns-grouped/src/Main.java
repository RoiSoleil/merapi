public class Main { sealed interface B {} record R1() implements B {} record R2(B b1) implements B {} record Root(R2 b2, R2 b3) {} record P(Object a, Object b) {}
 int f(Root r) { return switch (r) {
 case Root(R2(R1 a), R2(R1 _))
  -> 0;
 case Root(R2(R1 _), R2(R2 b))
  -> b.hashCode() == 0 ? 0 : 1;
 case Root(R2(R2 _), R2 _)
  -> 3;
 default
  -> 4; }; }
 int g(Object o) { return switch (o) {
 case P(String _, Integer i)
  -> i;
 case P(String _, Long _)
  -> 2;
 case P(String s, String t)
  -> s.length();
 case P(String s, Short _) when s.isEmpty()
  -> 5;
 case P(String _, Object _)
  -> 6;
 case P(_, String t)
  -> 7;
 case P(_, Object _)
  -> 8;
 default
  -> 9; }; }
 void h(Object o) { switch (o) {
 case P(P(String _, Integer _), P(Long _, Long _)): System.out.println(1); break;
 case P(P(String _, Integer _), P(Long _, Short _)) : System.out.println(2);
 case P(P(String _, Long _), P _): System.out.println(3); break;
 default: } }
 public static void main(String[] a) { Main c = new Main(); R1 x = new R1(); R2 y = new R2(x), z = new R2(y); System.out.print("" + c.f(new Root(y, y)) + c.f(new Root(y, z)) + c.f(new Root(z, y)));
  for (Object o : new Object[] { new P("a", 1), new P("a", 2L), new P("ab", "t"), new P("", (short) 1), new P("x", (short) 1), new P(1, "s"), new P(1, 1), new P(null, null), new P("s", null) }) System.out.print(c.g(o)); c.h(new P(new P("", 1), new P(1L, 1L))); c.h(new P(new P("", 1), new P(1L, (short) 1))); c.h(new P(new P("", 1L), new P(1, 1))); }
}
