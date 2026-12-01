import java.util.Optional;
import java.util.function.Function;

public class Main {
  interface Converter<T> {
    String name();
  }

  interface Base {}

  static class Impl implements Base {}

  static class BaseConverter<T extends Base> implements Converter<T> {
    final Class<T> type;

    BaseConverter(Class<T> type) {
      this.type = type;
    }

    public String name() {
      return "base " + type.getSimpleName();
    }
  }

  static <T> Function<Class<?>, T> factory2(Function<Class<?>, T> f) {
    return f;
  }

  static <T> Function<Class<?>, Converter<T>> factory(Function<Class<?>, Converter<T>> f) {
    return f;
  }

  static String over(Function<Class<?>, Converter<?>> f) {
    return "converter " + f.apply(Impl.class).name();
  }

  static String over(Runnable r) {
    return "runnable";
  }

  @SuppressWarnings("unchecked")
  static <U> Class<? extends U> wild(Class<?> c) {
    return (Class<? extends U>) c;
  }

  public static void main(String[] args) {
    Function<Class<?>, ?> a = factory2(raw -> Optional.of(raw).map(Main::wild).get());
    System.out.println(a.apply(Impl.class));
    Function<Class<?>, ? extends Converter<?>> b =
        factory(raw -> new BaseConverter<>(Optional.of(raw).<Class<? extends Base>>map(Main::wild).get()));
    System.out.println(b.apply(Impl.class).name());
    System.out.println(over(raw -> new BaseConverter<>(raw.asSubclass(Base.class))));
  }
}
