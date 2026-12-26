import java.util.*; import java.util.function.*;
class M {
 static List raw() { return null; } static <T> List<T> cp(Collection<? extends T> c) { return null; } static <T> T id(T t) { return t; }
 List<String> a() { return (cp(raw())); }
 List<String> b() { return cp(raw()); }
 void c(boolean b) { List<String> x = (cp(raw())); List<String> y; y = (cp(raw())); y = ((id(raw()))); Object o = (List<String>) (cp(raw())); y = b ? (cp(raw())) : cp(raw()); }
 void d() { cp((cp(raw()))); id((cp(raw()))).size(); Supplier<List<String>> s = () -> (cp(raw())); for (String q : (cp((List<String>) raw()))) { } }
 void e(int i) { List<String> z = switch (i) { case 1 -> (cp(raw())); default -> { yield (cp(raw())); } }; String[] t = { (String) (raw()).get(0) }; }
}
