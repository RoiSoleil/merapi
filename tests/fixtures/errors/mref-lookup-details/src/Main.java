import java.util.*;
import java.util.function.*;
class Main {
    Object c(List<Object> rs, Function<String, ?> f) { return rs.stream().map(f::apply); }
    static Object g(String s) { return s; }
    Object e(List<Object> rs) { return rs.stream().map(Main::g); }
    Object h(List<Object> rs, List<String> l) { return rs.stream().map(l::add); }
    Object i(List<Object> rs, List<?> l) { return rs.stream().map(l::add); }
    @interface Name { String value(); }
    interface Shape { }
    String join(String... parts) { return ""; }
    static <T, S> S map(Function<T, S> f, T t) { return f.apply(t); }
    Object j(List<Object> l) { return l.stream().map(Name::value); }
    Object k(List<Shape> l) { return l.stream().map(Integer::intValue); }
    Supplier<String> m() { return Main::join; }
    Function<Object, Object> n() { return List::size; }
}
