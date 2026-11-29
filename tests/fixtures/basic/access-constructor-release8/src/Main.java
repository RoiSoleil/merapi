import java.lang.reflect.Constructor;
import java.lang.reflect.Modifier;

public class Main {
  private final String name;

  private Main(String name) {
    this.name = name;
  }

  static class Builder {
    Main build() {
      return new Main("built");
    }
  }

  static class Inner {
    final int value;

    private Inner() {
      this(1);
    }

    private Inner(int value) {
      this.value = value;
    }
  }

  static class Thrower {
    private Thrower() throws java.io.IOException {}
  }

  static Object thrower() {
    try {
      return new Thrower();
    } catch (java.io.IOException e) {
      return null;
    }
  }

  class Sub extends Inner {
    Sub() {
      super(7);
    }
  }

  enum Kind {
    A {
      @Override
      int v() {
        return 1;
      }
    },
    B;

    int v() {
      return 0;
    }
  }

  static Object local() {
    class Local {
      private Local() {}
    }
    class User {
      Object make() {
        return new Local();
      }
    }
    return new User().make();
  }

  static void show(Class<?> c) {
    java.util.List<String> lines = new java.util.ArrayList<>();
    for (Constructor<?> k : c.getDeclaredConstructors()) {
      StringBuilder sb = new StringBuilder(c.getSimpleName()).append('(');
      for (Class<?> p : k.getParameterTypes()) {
        sb.append(p.getName().replace(Main.class.getName(), "M")).append(' ');
      }
      lines.add(sb.append(") ").append(Modifier.toString(k.getModifiers())).append(' ').append(k.isSynthetic()).append(' ').append(java.util.Arrays.toString(k.getExceptionTypes())).toString());
    }
    java.util.Collections.sort(lines);
    for (String l : lines) {
      System.out.println(l);
    }
  }

  public static void main(String[] args) {
    System.out.println(new Builder().build().name);
    System.out.println(new Inner().value + " " + new Main("m").new Sub().value);
    System.out.println(Kind.A.v() + " " + Kind.B.v());
    System.out.println(local().getClass().getSimpleName());
    show(Main.class);
    show(Inner.class);
    show(Kind.class);
    show(Kind.A.getClass());
    show(local().getClass());
    show(thrower().getClass());
  }
}
