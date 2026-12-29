package p;
import java.util.*;
import java.util.function.*;
public class Main {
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
    Optional.of(e).ifPresent(y -> y.getMessage());
    (true ? e : e).getMessage();
    e.f++;
    e.f = 3;
    e.getStackTrace();
    e.getClass();
    (switch (1) { default -> e; }).m();
  } }
}
