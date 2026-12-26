import java.util.*; import java.util.function.*; import java.util.stream.*;
class J1 { static List raw() { return new ArrayList(List.of("b")); } static <T> T head(List<T> l) { return l.get(0); } static List raw(Object o) { return null; } static String s(Object o) { return "O"; } static String s(char[] o) { return "c"; } static <T> T id(T t) { return t; } static <T> List<T> cp(List<T> l) { return l; }
 static class A { static List raw() { return null; } static List r(Object o) { return null; } static List q() { return null; } static List r2(List a, List b) { return a; } static List<String> r3(List<String> a, List<String> b) { return a; } }
 static void use(Supplier<List<String>> s) { }
 public static void main(String[] a) { boolean b = a.length == 0; int n = a.length;
  System.out.println(head(b ? raw() : raw()));
  System.out.println(new StringBuilder().append(head(b ? raw() : raw())));
  System.out.println(String.valueOf(head(b ? raw() : raw())));
  System.out.println(s(head(b ? raw() : raw())));
  System.out.println(String.valueOf(head(switch (n) { case 0 -> raw(); default -> raw(); })));
  System.out.println(String.valueOf(head(raw())));
  System.out.println(String.valueOf(head(id(raw()))));
  System.out.println(String.valueOf(head(cp(b ? raw() : raw()))));
  System.out.println(String.valueOf(head(b ? raw() : List.of("z"))));
  System.out.println(String.valueOf(head(b ? id(raw()) : cp(raw()))));
  System.out.println(String.valueOf(head((b ? (raw()) : raw()))));
 }
 void m(Map<String, List<String>> m, Optional<List<String>> o, Stream<List<String>> s, Stream<Integer> i) {
  use(A::raw);
  m.computeIfAbsent("a", A::r);
  o.orElseGet(A::q);
  s.reduce(A::r2);
  Object z = Stream.of(1).map(A::r).collect(Collectors.toList());
  List<List<String>> y = Stream.of(1).<List<String>>map(A::r).collect(Collectors.toList());
  Supplier<List<String>> x = A::raw;
  s.reduce(A::r3);
  Object w = i.map(A::r).toList();
  use(() -> A.raw());
  id(use2(A::raw));
  m.merge("a", raw(), A::r2);
  Function<Object, List<String>> f = b2() ? A::r : A::r;
 }
 static <T> T use2(Supplier<List<T>> t) { return null; } static boolean b2() { return true; }
}
