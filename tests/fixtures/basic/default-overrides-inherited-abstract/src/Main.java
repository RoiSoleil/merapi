interface Startable extends AutoCloseable {
  void stop();

  @Override
  default void close() {
    stop();
  }
}

interface Container<S extends Container<S>> {}

class Generic<S extends Generic<S>> implements Container<S>, AutoCloseable, Startable {
  public void stop() {
    System.out.println("stop " + getClass().getSimpleName());
  }
}

class Pg<S extends Pg<S>> extends Generic<S> {}

public class Main implements java.io.Closeable {
  private final Pg raw = new Pg();
  private final Pg<?> wild = new Pg<>();

  @Override
  public void close() {
    raw.close();
    wild.close();
  }

  public static void main(String[] args) {
    new Main().close();
  }
}
