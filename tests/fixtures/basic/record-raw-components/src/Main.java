import java.util.List;

public class Main {
    interface Bound<T extends Comparable<T>> {
    }

    record Implicit(List list, List<Class> classes) implements Bound<String> {
    }

    record Compact(List list) {
        Compact {
        }
    }

    record Explicit(List list) {
        Explicit(List list) {
            this.list = list;
        }
    }

    record Quiet(@SuppressWarnings("rawtypes") List list) {
    }

    enum Level implements Bound<Level> {
        LOW
    }
}
