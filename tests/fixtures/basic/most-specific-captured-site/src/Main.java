import java.util.ArrayList;
import java.util.List;

public class Main {
  interface For {}

  interface Attributes<F extends For> {
    Attributes<? super F> applyTo(MapAttributes<? super F> attrs);

    default Attributes<? super F> applyTo(Attributes<? super F> attrs) {
      System.out.println("attributes");
      return attrs;
    }
  }

  static class MapAttributes<F extends For> implements Attributes<F> {
    final List<String> applied = new ArrayList<>();

    public Attributes<? super F> applyTo(MapAttributes<? super F> attrs) {
      System.out.println("map");
      attrs.applied.add("x");
      return attrs;
    }
  }

  interface Publisher<T> {
    void subscribe(Subscriber<? super T> s);
  }

  interface Subscriber<T> {
    void onNext(T t);
  }

  interface CoreSubscriber<T> extends Subscriber<T> {}

  abstract static class Flux<T> implements Publisher<T> {
    public final void subscribe(Subscriber<? super T> s) {
      System.out.println("publisher");
    }

    public abstract void subscribe(CoreSubscriber<? super T> s);
  }

  static class Just<T> extends Flux<T> {
    public void subscribe(CoreSubscriber<? super T> s) {
      System.out.println("core");
    }
  }

  static <F extends For> MapAttributes<F> attrs(List<Attributes<? extends F>> attributes) {
    MapAttributes<F> res = new MapAttributes<>();
    for (Attributes<? extends F> attribute : attributes) {
      attribute.applyTo(res);
    }
    return res;
  }

  static <T> void forward(Flux<? extends T> source, CoreSubscriber<? super T> actual) {
    source.subscribe(actual);
  }

  public static void main(String[] args) {
    List<Attributes<? extends For>> list = new ArrayList<>();
    list.add(new MapAttributes<For>());
    System.out.println(attrs(list).applied);
    forward(new Just<String>(), s -> {});
  }
}
