import java.util.ArrayList;
import java.util.List;

public class Main {
  interface Node {
    default List<? extends Node> ancestors() {
      return List.of();
    }

    default String kind() {
      return "node";
    }
  }

  interface GenericNode<N extends GenericNode<N>> extends Node {
    N parent();

    @Override
    default List<N> ancestors() {
      List<N> out = new ArrayList<>();
      for (N p = parent(); p != null; p = p.parent()) {
        out.add(p);
      }
      return out;
    }

    @Override
    default String kind() {
      return "generic";
    }
  }

  interface ApexNode<T> extends GenericNode<ApexNode<?>> {}

  interface AccessNode extends Node {}

  abstract static class AbstractNode<B extends AbstractNode<B, N>, N extends Node & GenericNode<N>>
      implements GenericNode<N> {}

  abstract static class AbstractApexNode extends AbstractNode<AbstractApexNode, ApexNode<?>>
      implements ApexNode<Void> {
    final ApexNode<?> parent;

    AbstractApexNode(ApexNode<?> parent) {
      this.parent = parent;
    }

    @Override
    public ApexNode<?> parent() {
      return parent;
    }
  }

  static final class Leaf extends AbstractApexNode implements AccessNode {
    Leaf(ApexNode<?> parent) {
      super(parent);
    }

    String describe() {
      ApexNode<?> first = ancestors().get(0);
      StringBuilder sb = new StringBuilder(kind());
      for (ApexNode<?> a : ancestors()) {
        sb.append(' ').append(a == first);
      }
      return sb.toString();
    }
  }

  public static void main(String[] args) {
    Leaf root = new Leaf(null);
    Leaf mid = new Leaf(root);
    System.out.println(new Leaf(mid).describe());
  }
}
