import java.util.*;
import java.util.function.Supplier;

class A {
    static abstract class B { B() { } B(String s) { } }
    static class G<T> { }
    enum E { X }
    @interface N { }
    Supplier<B> a = B::new;
    Supplier<Number> b = Number::new;
    Supplier<G<?>> c = G<?>::new;
    Supplier<Runnable> d = Runnable::new;
    Supplier<Object> e = this::new;
    Supplier<Object> f = super::new;
    Supplier<E> g = E::new;
    Supplier<N> h = N::new;
    Supplier<G<G<?>>> i = G<G<?>>::new;
    Object m(List<String> l) { return l.stream().map(B::new).toList(); }
}
