import java.util.ArrayList;
import java.util.Collection;
import java.util.List;

public class Main {
  interface Subscriber<T> {
    void onNext(T item);
  }

  interface MultiSubscriber<T> extends Subscriber<T> {}

  static class Recorder<T> implements MultiSubscriber<T> {
    final List<T> items = new ArrayList<>();

    public void onNext(T item) {
      items.add(item);
    }
  }

  static class Subscribe<T> {
    final T item;

    Subscribe(T item) {
      this.item = item;
    }

    <S extends Subscriber<? super T>> S withSubscriber(S subscriber) {
      System.out.println("subscriber");
      subscriber.onNext(item);
      return subscriber;
    }

    <S extends MultiSubscriber<? super T>> S withSubscriber(S subscriber) {
      System.out.println("multi");
      subscriber.onNext(item);
      return subscriber;
    }
  }

  interface Configurer<O, B> {}

  static class Adapter<O, B> implements Configurer<O, B> {}

  static class LoginAdapter extends Adapter<String, Http> {}

  static class Builder<O, B> {
    <C extends Adapter<O, B>> C apply(C configurer) {
      System.out.println("adapter");
      return configurer;
    }

    <C extends Configurer<O, B>> C apply(C configurer) {
      System.out.println("configurer");
      return configurer;
    }
  }

  static class Http extends Builder<String, Http> {}

  static class Iter<T> {
    final List<T> values;

    Iter(List<T> values) {
      this.values = values;
    }

    <L extends List<? super T>> L readAll(L result) {
      System.out.println("list");
      result.addAll(values);
      return result;
    }

    <C extends Collection<? super T>> C readAll(C result) {
      System.out.println("collection");
      result.addAll(values);
      return result;
    }
  }

  static <X> void forward(Subscribe<X> s, MultiSubscriber<? super X> down) {
    s.withSubscriber(down);
  }

  public static void main(String[] args) {
    Recorder<String> r = new Subscribe<>("a").withSubscriber(new Recorder<>());
    forward(new Subscribe<>("b"), r);
    System.out.println(r.items);
    new Http().apply(new LoginAdapter());
    List<Integer> all = new Iter<>(List.of(1, 2)).readAll(new ArrayList<Integer>());
    System.out.println(all);
  }
}
