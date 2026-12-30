import java.util.function.*;
class A {
  static class Foo<T> { <U> void apply(Function<T, Consumer<U>> bar) {} <U> void ap2(Supplier<Consumer<U>> bar) {} <U> void ap3(Consumer<U> bar) {}  <U> void ap4(Function<T, Function<U,U>> bar) {}}
  static class Bar { void setBar(String bar){} String x(String s) {return s;} }
  void t(Bar b) { new Foo<Bar>().apply(bar -> bar::setBar); new Foo<Bar>().ap2(() -> b::setBar); new Foo<Bar>().ap3(b::setBar);new Foo<Bar>().ap4(bar -> bar::x); new Foo<Bar>().ap2(() -> s -> {});  new Foo<Bar>().ap2(() -> (Integer s) -> {}); }
}
