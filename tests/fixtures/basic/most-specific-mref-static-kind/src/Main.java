import java.util.function.BiConsumer;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
  interface Getter<T> {
    Object apply(T source);
  }

  interface Setter<T, U> {
    void accept(T t, U u);
  }

  interface Disposable {
    void destroy();
  }

  static class Name {
    final String value;

    Name(String value) {
      this.value = value;
    }

    String first() {
      return value;
    }

    Name rename(String other) {
      return new Name(other);
    }

    static String fixed() {
      return "fixed";
    }
  }

  static class Holder<T> {
    final String kind;

    Holder(Supplier<T> init, Consumer<T> dispose) {
      kind = "consumer";
    }

    Holder(Supplier<T> init, Disposable dispose) {
      kind = "disposable";
    }
  }

  static <A> String tag(String name, Function<A, String> f) {
    return name + ":function";
  }

  static <A> String tag(String name, Supplier<String> f) {
    return name + ":supplier";
  }

  static String on(String id, Runnable r) {
    return id + ":runnable";
  }

  static String on(String id, Consumer<Name> c) {
    return id + ":consumer";
  }

  static <T> String field(Getter<T> g) {
    return "getter";
  }

  static <T, U> String field(Setter<T, U> s) {
    return "setter";
  }

  static String step(String text, Runnable body) {
    return "a0";
  }

  static <T> String step(String text, Consumer<T> body) {
    return "a1";
  }

  static <T, U> String step(String text, BiConsumer<T, U> body) {
    return "a2";
  }

  public static void main(String[] args) {
    Name n = new Name("x");
    System.out.println(tag("first", Name::first));
    System.out.println(tag("fixed", Name::fixed));
    System.out.println(tag("bound", n::first));
    System.out.println(on("first", Name::first));
    System.out.println(field(Name::first));
    System.out.println(field(Name::rename));
    System.out.println(step("call", Name::first));
    System.out.println(step("update", Name::rename));
    System.out.println(new Holder<>(() -> n, Name::first).kind);
  }
}
