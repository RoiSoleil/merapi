import java.util.function.Function;

class T {
  interface Converter<C> {}

  interface Base {}

  interface Other {}

  static class Impl implements Base {}

  static class Sibling implements Base {}

  static class BaseConverter<C extends Base> implements Converter<C> {
    BaseConverter(Class<C> type) {}
  }

  static <C> Function<Class<?>, Converter<C>> factory(Function<Class<?>, Converter<C>> f) {
    return f;
  }

  void wrong() {
    Object a = factory(raw -> new BaseConverter<>(raw.asSubclass(Other.class)));
    Function<Class<?>, Converter<String>> b = factory(raw -> new BaseConverter<>(raw.asSubclass(Base.class)));
    Function<Class<?>, Converter<Impl>> c = factory(raw -> new BaseConverter<>(raw.asSubclass(Sibling.class)));
    Function<Class<?>, Converter<Impl>> d = factory(raw -> new BaseConverter<>(raw.asSubclass(Base.class)));
  }
}
