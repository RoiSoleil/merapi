import java.util.function.Function;

class T {
  interface Visitor<V> {
    V visit();
  }

  static class DefaultVisitor<V> implements Visitor<V> {
    public V visit() {
      return null;
    }
  }

  interface Box<B> {}

  static <A> A accept(Visitor<A> visitor) {
    return visitor.visit();
  }

  static <R> R map(Function<String, ? extends R> f) {
    return f.apply("");
  }

  void wrong() {
    Box<String> a = map(e -> accept(new DefaultVisitor<Box<?>>() {}));
    String b = map(e -> accept(new DefaultVisitor<Box<?>>()));
  }
}
