import java.lang.annotation.ElementType;
import java.lang.annotation.Target;
import java.util.AbstractMap;
import java.util.Comparator;
import java.util.Map;

@Target(ElementType.TYPE_USE)
@interface Nullable {}

class Ord<T extends @Nullable Object> {
  final Comparator<T> c;

  Ord(Comparator<T> c) {
    this.c = c;
  }

  static <T extends @Nullable Object> Ord<T> from(Comparator<T> c) {
    return new Ord<>(c);
  }

  <T2 extends T> Ord<Map.Entry<T2, ?>> onKeys() {
    return new Ord<Map.Entry<T2, ?>>((a, b) -> c.compare(a.getKey(), b.getKey()));
  }

  <S extends T> Ord<S> narrow() {
    return new Ord<S>(c::compare);
  }
}

class Box<K> {
  int keys(Comparator<? super K> c, K a, K b) {
    Ord<Map.Entry<K, ?>> o = Ord.from(c).<K>onKeys();
    return o.c.compare(new AbstractMap.SimpleEntry<>(a, 1), new AbstractMap.SimpleEntry<>(b, 2));
  }
}

public class Main {
  public static void main(String[] args) {
    Ord<Comparable<?>> natural = new Ord<>((a, b) -> a.toString().compareTo(b.toString()));
    Ord<String> s = natural.<String>narrow();
    System.out.println(s.c.compare("a", "b"));
    System.out.println(new Box<String>().keys(Comparator.<String>naturalOrder(), "y", "x"));
  }
}
