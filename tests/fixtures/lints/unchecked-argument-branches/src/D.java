import java.util.*; import java.util.function.*; import java.util.stream.*;
class D {
 static List raw() { return null; }
 static <T> List<T> cp(Collection<? extends T> c) { return null; }
 static <T> T sup(Supplier<T> s) { return null; } static <T> T id(T t) { return t; }
 static void ng(Collection<? extends Number> c) { } static void ng2(Collection<String> c) { }
 static <T> void mix(T t, Collection<?> c, Collection<? extends Number> d) { } static <T> void mix2(Collection<? extends Number> d, Collection<T> t) { }
 static void run(Supplier<List<String>> r) { } static <T> void obj(T t, List<String> l) { }
 D(List<String> l) { }
 void m(boolean b, int i) {
  ng(b ? raw() : raw()); ng2(b ? raw() : null);
  ng2(switch (i) { case 1 -> raw(); default -> { Collection<String> z = raw(); yield raw(); } });
  mix2(b ? List.of(1) : List.of(2), raw());
  mix2(b ? raw() : List.of(2), raw());
  Collection<String> c = b ? raw() : raw();
  Collection<String> d = switch (i) { case 1 -> raw(); default -> raw(); };
  run(() -> b ? raw() : raw()); run(() -> raw()); run(() -> { List<String> q = raw(); return b ? q : raw(); });
  List<String> e = sup(() -> b ? raw() : raw());
  List<String> f = sup(() -> { List<String> q = b ? raw() : raw(); return q; });
  new D(b ? raw() : raw()); new D((b ? raw() : raw())) { };
  List<String> g = id(b ? raw() : raw());
  Function<Integer, List<String>> h = x -> b ? raw() : raw();
  ng2(b ? new ArrayList<String>() { { List<String> w = raw(); addAll(raw()); } } : null);
  obj(b ? 1 : "", b ? raw() : raw());
  obj(raw(), (b ? raw() : raw()));
  cp((b ? raw() : raw()));
  cp(b ? (i > 0 ? raw() : raw()) : raw());
  cp(b ? switch (i) { case 1 -> raw(); default -> raw(); } : raw());
  Arrays.asList(b ? raw() : raw(), raw());
 }
 List<String> r(boolean b) { return b ? raw() : raw(); }
}
