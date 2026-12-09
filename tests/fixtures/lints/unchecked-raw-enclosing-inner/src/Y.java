import java.util.function.*;

class Y<T> {
    class In {}
    class Gen<U> {}
    void m() {
        Supplier<In> a = In::new;
        Supplier<Y<T>.In> b = In::new;
        Supplier<In> c = () -> new In();
        Supplier<Gen<String>> d = Gen::new;
        Supplier<Gen<String>> e = Gen<String>::new;
        Object o = (Supplier<In>) In::new;
    }
}
