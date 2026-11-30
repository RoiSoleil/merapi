import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.function.BiFunction;
import java.util.function.Function;
import java.util.function.Supplier;
import java.util.stream.Stream;

public class Main {
  sealed interface Exchange permits Uni, Req, Other {}

  record Uni(String m) implements Exchange {}

  record Req(String a, String b) implements Exchange {}

  record Other() implements Exchange {}

  static List<String> messages(List<? extends Exchange> exchanges) {
    return exchanges.stream().flatMap(e -> switch (e) {
      case Uni u -> Stream.of(u.m());
      case Req r -> Stream.of(r.a(), r.b());
      default -> Stream.empty();
    }).toList();
  }

  static Optional<Boolean> required(Optional<String> value) {
    return value.flatMap(v -> switch (v) {
      case "TRUE" -> Optional.of(true);
      case "FALSE" -> Optional.of(false);
      case "UNSPECIFIED" -> Optional.empty();
      default -> throw new IllegalArgumentException(v);
    });
  }

  static <T> T rethrow(Supplier<T> s) {
    return s.get();
  }

  static Stream<String> process(String scheme, boolean ignore) {
    return rethrow(() -> switch (scheme) {
      case "file" -> Stream.of("dir");
      case "jar" -> ignore ? Stream.empty() : Stream.of("jar");
      default -> throw new IllegalStateException(scheme);
    });
  }

  static List<String> blocks(List<Exchange> es) {
    return es.stream().flatMap(e -> switch (e) {
      case Uni u -> {
        String m = u.m().toUpperCase();
        yield Stream.of(m);
      }
      case Req r -> {
        if (r.a().isEmpty()) {
          yield Stream.empty();
        }
        yield Stream.of(r.a());
      }
      case Other o -> Stream.empty();
    }).toList();
  }

  static final class Recipe<T> {
    final T value;

    Recipe(T value) {
      this.value = value;
    }

    static <T> Recipe<T> premade(T t) {
      return new Recipe<>(t);
    }

    static <T> Recipe<T> error(String why) {
      return new Recipe<>(null);
    }

    <U> Recipe<U> then(Function<T, Recipe<U>> f) {
      return f.apply(value);
    }
  }

  static Recipe<List<String>> status(int sw) {
    return Recipe.premade(sw).then(r -> switch (r) {
      case 0x9000 -> Recipe.premade(List.<String>of());
      case 0x6320, 0x6330 -> Recipe.premade(new ArrayList<>(List.of("x")));
      default -> Recipe.error("failed");
    });
  }

  interface Ctx {}

  record Enroll(String dto) implements Ctx {}

  record Agent(String id) implements Ctx {}

  static <T> Optional<T> handle(String header, BiFunction<String, String, Optional<T>> f) {
    return f.apply(header, header);
  }

  static Optional<Ctx> authenticate(String header) {
    return handle(header, (token, typ) -> switch (typ) {
      case "enrollment" -> Optional.of(token).map(dto -> new Enroll(dto));
      case "agent" -> Optional.of(new Agent(token)).map(i -> i);
      default -> {
        System.out.println("unknown " + typ);
        yield Optional.empty();
      }
    });
  }

  static <T> int count(List<T> l) {
    return l.size();
  }

  public static void main(String[] args) {
    System.out.println(messages(List.of(new Uni("x"), new Req("y", "z"), new Other())));
    System.out.println(required(Optional.of("TRUE")) + " " + required(Optional.of("UNSPECIFIED")));
    System.out.println(process("file", false).toList() + " " + process("jar", true).toList());
    System.out.println(blocks(List.of(new Uni("u"), new Req("", "b"), new Req("a", "b"), new Other())));
    System.out.println(status(0x9000).value + " " + status(0x6320).value + " " + status(1).value);
    System.out.println(authenticate("enrollment") + " " + authenticate("agent") + " " + authenticate("x"));
    int k = args.length;
    System.out.println(count(switch (k) {
      case 0 -> List.of("a", "b");
      default -> new ArrayList<>();
    }));
  }
}
