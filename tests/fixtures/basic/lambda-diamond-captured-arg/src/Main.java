import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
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

  static <T> Function<Class<?>, Converter<T>> factory(Function<Class<?>, Converter<T>> f) {
    return f;
  }

  static <T> Function<Class<?>, T> factory2(Function<Class<?>, T> f) {
    return f;
  }

  static <T> Function<Class<?>, List<Converter<T>>> factory3(Function<Class<?>, List<Converter<T>>> f) {
    return f;
  }

  static <T> Function<Class<?>, Converter<? super T>> factory4(Function<Class<?>, Converter<? super T>> f) {
    return f;
  }

  static <T extends Base> T make2(Class<T> c) {
    return null;
  }

  static <T extends Base> BaseConverter<T> make(Class<T> t) {
    return new BaseConverter<>(t);
  }

  interface ParamConverter<T> {
    T fromString(String value);
  }

  static class BaseParam<T extends Base> implements ParamConverter<T> {
    final Class<T> type;

    BaseParam(Class<T> type) {
      this.type = type;
    }

    public T fromString(String value) {
      return null;
    }

    public String toString() {
      return "param " + type.getSimpleName();
    }
  }

  static final class Provider {
    private final Map<Class<?>, Function<Class<?>, ParamConverter<?>>> factories = new LinkedHashMap<>();

    Provider() {
      factories.put(Base.class, raw -> new BaseParam<>(raw.asSubclass(Base.class)));
    }

    @SuppressWarnings("unchecked")
    <T> ParamConverter<T> getConverter(Class<T> raw) {
      for (Map.Entry<Class<?>, Function<Class<?>, ParamConverter<?>>> e : factories.entrySet()) {
        if (e.getKey().isAssignableFrom(raw)) {
          return (ParamConverter<T>) e.getValue().apply(raw);
        }
      }
      return null;
    }
  }

  public static void main(String[] args) {
    Object f = factory(raw -> new BaseConverter<>(raw.asSubclass(Base.class)));
    Function<Class<?>, ? extends Converter<?>> g = factory(raw -> make(raw.asSubclass(Base.class)));
    System.out.println(f != null);
    System.out.println(g.apply(Impl.class).name());
    System.out.println(new Provider().getConverter(Impl.class));
    Object a = factory2(raw -> make2(raw.asSubclass(Base.class)));
    Function<Class<?>, ? extends List<? extends Converter<?>>> b =
        factory3(raw -> List.of(new BaseConverter<>(raw.asSubclass(Base.class))));
    Function<Class<?>, ? extends Converter<?>> c = factory4(raw -> new BaseConverter<>(raw.asSubclass(Base.class)));
    Function<Class<?>, ? extends Converter<?>> d =
        factory(raw -> Optional.of(raw.asSubclass(Base.class)).map(BaseConverter::new).get());
    System.out.println(a != null);
    System.out.println(b.apply(Impl.class).get(0).name() + " " + c.apply(Impl.class).name() + " " + d.apply(Impl.class).name());
  }
}
