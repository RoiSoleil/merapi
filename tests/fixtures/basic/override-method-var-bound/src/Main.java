import java.util.Arrays;
import java.util.Iterator;

abstract class Ord<T> {
  public <E extends T> E min(E a, E b) {
    return a;
  }

  public <E extends T> E min(Iterator<E> it) {
    return it.next();
  }

  public <E extends T> E min(E a, E b, E c, E... rest) {
    return a;
  }
}

class Rev extends Ord<Comparable<?>> {
  @Override
  public <E extends Comparable<?>> E min(E a, E b) {
    return b;
  }

  @Override
  public <E extends Comparable<?>> E min(Iterator<E> it) {
    it.next();
    return it.next();
  }

  @Override
  public <E extends Comparable<?>> E min(E a, E b, E c, E... rest) {
    return rest.length > 0 ? rest[0] : c;
  }
}

public class Main {
  public static void main(String[] args) {
    Ord<Comparable<?>> o = new Rev();
    System.out.println(o.min("a", "b"));
    System.out.println(o.min(Arrays.<Comparable<?>>asList("a", "b").iterator()));
    System.out.println(o.min("a", "b", "c", "d"));
    System.out.println(o.min("a", "b", "c"));
  }
}
