import java.io.ByteArrayOutputStream;
import java.io.FilterOutputStream;
import java.io.OutputStream;
import java.time.Duration;

public class Main {
  static class Codec {}

  static class NoOp extends Codec {}

  abstract static class Builder<T, C extends Codec, B extends Builder<T, C, B>> {}

  static class Out<C extends Codec, T extends Out<C, T, B>, B extends Builder<T, C, B>>
      extends FilterOutputStream {
    Out(OutputStream o, C c, boolean b) {
      super(o);
    }
  }

  interface Space {}

  interface Point<S extends Space, P extends Point<S, P>> {}

  interface Plane<S extends Space, P extends Point<S, P>, H extends Plane<S, P, H, I>, I extends Sub<S, P, H, I>> {}

  interface Sub<S extends Space, P extends Point<S, P>, H extends Plane<S, P, H, I>, I extends Sub<S, P, H, I>> {}

  static class E1 implements Space {}

  static class V1 implements Point<E1, V1> {}

  static class Op implements Plane<E1, V1, Op, Sop> {}

  static class Sop implements Sub<E1, V1, Op, Sop> {}

  static class Tree<S extends Space, P extends Point<S, P>, H extends Plane<S, P, H, I>, I extends Sub<S, P, H, I>> {
    final Object attr;

    Tree(Object attr) {
      this.attr = attr;
    }

    Tree(I cut, Tree<S, P, H, I> plus, Tree<S, P, H, I> minus, Object attr) {
      this.attr = plus.attr + "/" + minus.attr + "/" + attr;
    }
  }

  interface AState<S extends AState<S, E, V>, E extends AEdge<S, E, V>, V extends AVertex<S, E, V>> {}

  interface AEdge<S extends AState<S, E, V>, E extends AEdge<S, E, V>, V extends AVertex<S, E, V>> {}

  interface AVertex<S extends AState<S, E, V>, E extends AEdge<S, E, V>, V extends AVertex<S, E, V>> {}

  interface Skip<S extends AState<S, E, ?>, E extends AEdge<S, E, ?>> {}

  static class DurSkip<S extends AState<S, E, ?>, E extends AEdge<S, E, ?>> implements Skip<S, E> {
    DurSkip(Duration d) {}
  }

  static class Composing<S extends AState<S, E, ?>, E extends AEdge<S, E, ?>> implements Skip<S, E> {
    Composing(Skip<S, E> a, Skip<S, E> b) {}
  }

  static class St implements AState<St, Ed, Vx> {}

  static class Ed implements AEdge<St, Ed, Vx> {}

  static class Vx implements AVertex<St, Ed, Vx> {}

  static int skips;

  static void with(Skip<St, Ed> s) {
    skips++;
  }

  static OutputStream stream() {
    return new Out<>(new ByteArrayOutputStream(), new NoOp(), true);
  }

  static Tree<E1, V1, Op, Sop> tree(boolean whole) {
    if (whole) {
      return new Tree<>(Boolean.TRUE);
    }
    return new Tree<>(new Sop(), new Tree<>(Boolean.FALSE), new Tree<>(Boolean.TRUE), null);
  }

  public static void main(String[] args) {
    System.out.println(stream().getClass().getSimpleName());
    System.out.println(tree(true).attr + " " + tree(false).attr);
    with(new DurSkip<>(Duration.ZERO));
    Skip<St, Ed> scope = new DurSkip<>(Duration.ofSeconds(1));
    with(new Composing<>(scope, new DurSkip<>(Duration.ofSeconds(2))));
    System.out.println(skips);
  }
}
