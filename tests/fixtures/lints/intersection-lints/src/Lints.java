import java.util.function.Function;
import java.util.function.IntUnaryOperator;

interface Closing extends AutoCloseable {
    void close() throws InterruptedException;
}

interface Plain {
}

interface AlsoClosing extends AutoCloseable {
    void close() throws InterruptedException;
}

interface Contract {
    void close() throws InterruptedException;
}

class Unrelated {
    public void close() throws InterruptedException {
    }
}

class Lints<T extends Function<String, String> & IntUnaryOperator> {
    Object field = (Function<String, String> & IntUnaryOperator) null;

    <U extends Closing & Plain> void closing() {
    }

    <U extends Plain & AutoCloseable> void inherited() {
    }

    @SuppressWarnings({"overloads", "try"})
    <U extends Function<String, String> & IntUnaryOperator & Closing> void suppressed() {
    }

    <U extends Closing & AlsoClosing, V extends Contract & AutoCloseable> void merged() {
    }

    <U extends Unrelated & AutoCloseable, V extends Comparable & Closing> void unrelated() {
    }

    Object cast(Object o) {
        return (Closing & Plain) o;
    }
}
