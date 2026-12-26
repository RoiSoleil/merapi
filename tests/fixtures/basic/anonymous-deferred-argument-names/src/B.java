class B {
  static class S { S(Object... o) { } S(Object a, S b) { } S(int i, Object b) { } }
  static class G<T> { G(T t) { } }
  <T> T id(T t) { return t; }
  Object a(Object r, boolean c) { return new S(r, c ? r : new S(1) { }) { int outer; }; }
  Object b(Object r, boolean c) { return new S(r, new S(2) { }) { int outer; }; }
  Object c(Object r, boolean c) { return new S(r, id(new S(3) { })) { int outer; }; }
  Object d(Object r, boolean c) { return new S(r, id(c ? r : new S(3) { })) { int outer; }; }
  Object g(Object r, int c) { return new G<Object>(switch (c) { case 1 -> r; default -> new S(4) { }; }) { int outer; }; }
  Object h(Object r, int c) { return new G<Runnable>(() -> { new S(4) { }; }) { int outer; }; }
  Object i(Object r, boolean c) { return new S(c ? new S(5) { } : r, c ? r : new S(6) { }) { int outer; }; }
  Object j(Object r, boolean c) { return new S(r, c ? r : new S(1) { }); }
}
