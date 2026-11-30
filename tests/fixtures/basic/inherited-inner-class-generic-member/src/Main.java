import java.util.List;
import java.util.function.BiConsumer;

public class Main {
  abstract static class Decoder<M> {
    final List<Object> data;

    Decoder(List<Object> data) {
      this.data = data;
    }

    public class Memento {
      @SuppressWarnings("unchecked")
      public <T> T ofDataAt(int index) {
        return (T) data.get(index);
      }

      public M message() {
        return null;
      }
    }

    abstract M decode(Memento memento);
  }

  record Event(String mode, Long id) {}

  static class EventDecoder extends Decoder<Event> {
    EventDecoder(List<Object> data) {
      super(data);
    }

    @Override
    Event decode(Memento memento) {
      Event unused = memento.message();
      return new Event(memento.ofDataAt(0), memento.ofDataAt(1));
    }
  }

  abstract static class NodeValidator<T> {
    protected Performer<T> on(T node) {
      return new Performer<>(node);
    }

    protected class Performer<N> {
      final N node;

      Performer(N node) {
        this.node = node;
      }

      protected Performer<N> performIfEnabled(String inspection, BiConsumer<N, StringBuilder> action) {
        StringBuilder out = new StringBuilder(inspection);
        action.accept(node, out);
        System.out.println(out);
        return this;
      }

      protected Performer<N> performIfEnabled(String inspection, Runnable action) {
        action.run();
        return this;
      }
    }
  }

  abstract static class QueryValidator<T extends CharSequence> extends NodeValidator<T> {
    protected Performer<T> validateQuery(T query) {
      return on(query);
    }
  }

  static class ProcedureValidator extends QueryValidator<String> {
    void checkForRoot(String query, StringBuilder out) {
      out.append(" root ").append(query);
    }

    void validateRoot(String query, StringBuilder out) {
      out.append(" valid ").append(query.length());
    }

    @Override
    protected NodeValidator<String>.Performer<String> validateQuery(String query) {
      return super.validateQuery(query)
          .performIfEnabled("a", this::checkForRoot)
          .performIfEnabled("b", this::validateRoot);
    }
  }

  public static void main(String[] args) {
    System.out.println(new EventDecoder(List.of("run", 3L)).decode(new EventDecoder(List.of("x", 4L)).new Memento()));
    new ProcedureValidator().validateQuery("q");
  }
}
