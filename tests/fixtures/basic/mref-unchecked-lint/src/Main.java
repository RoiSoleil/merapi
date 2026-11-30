import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.function.BiFunction;
import java.util.function.Function;

public class Main {
  static class Base {}

  static class Box<T> {
    final String name;

    Box(Class<Base> c) {
      name = c.getSimpleName();
    }
  }

  static <R> R pick(Function<Class, ? extends R> f) {
    return f.apply(Base.class);
  }

  List<String> names(Class<Base> c) {
    return Collections.singletonList(c.getSimpleName());
  }

  static <X> X ident(Class<X> c, List<X> l) {
    return l.isEmpty() ? null : l.get(0);
  }

  static void consume(Class<Base> c) {
    System.out.println("consumed " + c.getSimpleName());
  }

  static List raw(Class c) {
    return Arrays.asList(c.getName());
  }

  public static void main(String[] args) {
    Main m = new Main();
    List<String> r = pick(m::names);
    System.out.println(r);
    Function<Class, List<Integer>> f = m::names;
    System.out.println(f.apply(Base.class).size());
    Function<Class, Box<String>> g = Box::new;
    System.out.println(g.apply(Base.class).name);
    Function<Class, Box<String>> explicit = Box<String>::new;
    System.out.println(explicit.apply(Base.class).name);
    Box<String> picked = pick(Box<String>::new);
    System.out.println(picked.name);
    BiFunction<Class<String>, List, String> h = Main::ident;
    System.out.println(h.apply(String.class, Arrays.asList("first")));
    List<String> y = pick(Main::raw);
    System.out.println(y.size());
    Object w = pick(Main::raw);
    System.out.println(w);
    java.util.function.Consumer<Class> consumer = Main::consume;
    consumer.accept(Base.class);
    java.util.stream.Stream.of(Base.class).forEach(Main::consume);
  }
}
