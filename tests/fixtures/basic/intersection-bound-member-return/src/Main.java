import java.util.HashMap;
import java.util.Map;
import java.util.Optional;
import java.util.function.BiFunction;

public class Main {
    interface Document {
        Optional<? extends Document> getParent();
        Map<String, Object> getData();
    }

    interface HasParent<P extends Document> extends Document {
        @Override
        Optional<P> getParent();
    }

    record Root(Map<String, Object> getData) implements Document {
        public Optional<? extends Document> getParent() {
            return Optional.empty();
        }
    }

    record Child(Root parent, Map<String, Object> getData) implements HasParent<Root> {
        public Optional<Root> getParent() {
            return Optional.ofNullable(parent);
        }
    }

    static <P extends Document, DOC extends Document & HasParent<P>>
            DOC deepCopy(DOC document, BiFunction<P, Map<String, Object>, DOC> constructor) {
        return constructor.apply(document.getParent().orElse(null), new HashMap<>(document.getData()));
    }

    static class Named {
        String name() {
            return "named";
        }
    }

    interface Labeled {
        String label();
    }

    static class Both extends Named implements Labeled {
        public String label() {
            return "label";
        }
    }

    static <T extends Named & Labeled> String describe(T t) {
        return t.name() + "/" + t.label();
    }

    public static void main(String[] args) {
        Root root = new Root(Map.of("k", "v"));
        Child copy = deepCopy(new Child(root, Map.of("a", 1)), Child::new);
        System.out.println(copy.getParent().get().getData() + " " + copy.getData());
        System.out.println(describe(new Both()));
    }
}
