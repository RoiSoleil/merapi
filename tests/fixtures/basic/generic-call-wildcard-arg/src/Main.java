import java.util.Set;
import java.util.TreeSet;
import java.util.function.Function;

public class Main {
  static class S<T> {
    final T value;

    S(T value) {
      this.value = value;
    }
  }

  enum M {
    SAME {
      @Override
      <T> S<?> mutate(S<T> s) {
        return s;
      }
    },
    WRAP {
      @Override
      <T> S<?> mutate(S<T> s) {
        return new S<>("[" + s.value + "]");
      }
    };

    abstract <T> S<?> mutate(S<T> s);
  }

  static <T> void verify(S<T> s, int level) {
    System.out.println(level + " " + s.value);
    if (level < 2) {
      for (M m : M.values()) {
        verify(m.mutate(s), level + 1);
      }
    }
  }

  static class Tok<T> {
    final Class<T> c;

    Tok(Class<T> c) {
      this.c = c;
    }

    static <T> Tok<T> of(Class<T> c) {
      return new Tok<>(c);
    }

    Class<? super T> raw() {
      return c.getSuperclass();
    }

    Set<Tok<? super T>> types() {
      Set<Tok<? super T>> out = new TreeSet<>((a, b) -> a.c.getName().compareTo(b.c.getName()));
      out.add(this);
      return out;
    }
  }

  static class Fl<E> {
    final Iterable<E> it;

    Fl(Iterable<E> it) {
      this.it = it;
    }

    static <E> Fl<E> from(Iterable<E> it) {
      return new Fl<>(it);
    }

    <T> Fl<T> transform(Function<? super E, T> f) {
      java.util.List<T> out = new java.util.ArrayList<>();
      for (E e : it) {
        out.add(f.apply(e));
      }
      return new Fl<>(out);
    }

    E first() {
      return it.iterator().next();
    }
  }

  static Object superOf(Class<?> clazz) {
    return Fl.from(Tok.of(clazz).types()).transform(Tok::raw).first();
  }

  public static void main(String[] args) {
    verify(new S<>("x"), 0);
    System.out.println(superOf(Integer.class));
  }
}
