import java.util.ArrayList;
import java.util.List;
import java.util.function.BiFunction;
import java.util.function.Function;

public class Main {
  record Tuple2<A, B>(A _1, B _2) {
    static <A, B> Tuple2<A, B> of(A a, B b) {
      return new Tuple2<>(a, b);
    }
  }

  interface Map<K, V> {
    List<Tuple2<K, V>> entries();

    default <T1, T2> Tuple2<List<T1>, List<T2>> unzip(
        BiFunction<? super K, ? super V, Tuple2<? extends T1, ? extends T2>> unzipper) {
      return unzip(e -> unzipper.apply(e._1(), e._2()));
    }

    default <T1, T2> Tuple2<List<T1>, List<T2>> unzip(
        Function<? super Tuple2<K, V>, Tuple2<? extends T1, ? extends T2>> unzipper) {
      List<T1> a = new ArrayList<>();
      List<T2> b = new ArrayList<>();
      for (Tuple2<K, V> e : entries()) {
        Tuple2<? extends T1, ? extends T2> t = unzipper.apply(e);
        a.add(t._1());
        b.add(t._2());
      }
      return Tuple2.of(a, b);
    }
  }

  static <K extends Comparable<? super K>, V> Map<K, V> emptyMap() {
    return List::of;
  }

  public static void main(String[] args) {
    System.out.println(emptyMap().unzip(x -> Tuple2.of(x, x)));
    System.out.println(emptyMap().unzip((k, v) -> Tuple2.of(Tuple2.of(k, v), Tuple2.of(k, v))));
    System.out.println(emptyMap().unzip((k, v) -> Tuple2.of(k, k)));
  }
}
