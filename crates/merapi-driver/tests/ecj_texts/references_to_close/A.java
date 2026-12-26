import java.util.function.*;
class A { static class R implements AutoCloseable { public void close() { } R self() { return this; } }
  static R mk() { return new R(); }
  void a() { R r = new R(); Runnable k = r::close; k.run(); }
  void c() { R r = new R(); AutoCloseable k = r::close; }
  void d() { AutoCloseable k = mk()::close; Runnable q = mk()::close; }
  void e() { Supplier<R> s = new R()::self; AutoCloseable t = (AutoCloseable) new R()::close; Runnable u = (Runnable) new R()::close; }
  void f(boolean b) { AutoCloseable t = b ? new R()::close : null; Runnable u = b ? new R()::close : new R()::close; }
  AutoCloseable g() { return new R()::close; } Runnable h() { return new R()::close; }
  void i() { Supplier<R> s = R::new; Object o = (Runnable) new R()::close; x(new R()::close); y(new R()::close); }
  void x(Runnable r) { } void y(AutoCloseable r) { }
  void z() throws Exception { try (AutoCloseable k = new R()::close) { } AutoCloseable l = () -> { }; AutoCloseable m = new R()::close; m.close(); }
  AutoCloseable fl = new R()::close; Runnable fr = new R()::close;
}
