package p;
import java.util.*;
import java.util.function.*;
class U {
  static void g(int i) throws q.A1, q.A2 { if (i == 0) throw new q.A1(); throw new q.A2(); }
  static <T> T id(T t) { return t; }
  void f() { try { g(0); } catch (q.A1 | q.A2 e) {
    e.getMessage();
    (e).getMessage();
    System.out.println(e.f);
    System.out.println(e.sf);
    System.out.println(e.m());
    System.out.println(e.sm());
    var x = e;
    x.getMessage();
    x.m();
    Supplier<String> s = e::getMessage;
    IntSupplier t = e::m;
    Supplier<String> u = () -> e.getMessage();
    new Object() { void h() { e.getMessage(); e.m(); } };
    id(e).getMessage();
    Optional.of(e).ifPresent(y -> y.getMessage());
    Optional.of(e).get().getMessage();
    List.of(e).get(0).m();
    (true ? e : e).getMessage();
    e.self().getMessage();
    e.f++;
    e.f = 3;
    e.getStackTrace();
    e.getClass();
    var z = id(x); z.m();
    for (var w : List.of(e)) w.m();
    for (var w : Arrays.asList(e, e)) w.m();
    (switch (1) { default -> e; }).m();
    new ArrayList<>(List.of(e)).get(0).m();
  } }
}
