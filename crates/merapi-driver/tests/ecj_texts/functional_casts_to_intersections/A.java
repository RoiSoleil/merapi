import java.io.Serializable;
import java.util.function.Function;

class A {
    @SuppressWarnings("unchecked")
    A(int p) { this((Function<String, String> & Serializable) String::trim); }

    A(Function<String, String> f) { }

    Object m() { return (Function<String, String> & Serializable) x -> x; }

    Object n() { return (Runnable & Serializable) () -> { }; }

    Object o() { return (Function<String, String>) String::trim; }
}
