import java.util.function.*;
class SE<T> {
    class In {}
    static void s() { Supplier<Object> si = In::new; }
}
class SF {
    class In {}
    static void s() { Supplier<Object> si = In::new; Supplier<In> s2 = In::new; }
}
