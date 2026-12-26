import java.util.stream.*;
class F {
  String a(Stream<String> s) { String f = "(%s)"; return s.map(f::formatted).collect(Collectors.joining()); }
  String b(Stream<String> s) { return s.map("(%s)"::formatted).collect(Collectors.joining()); }
  static final String C = "x%s";
  String c(Stream<String> s) { return s.map(C::formatted).collect(Collectors.joining()); }
  String d(Stream<String> s) { final String f = "(%s)"; return s.map(f::formatted).collect(Collectors.joining()); }
  String e(Stream<String> s) { final String f = "(%s)"; return s.map(("a" + f)::formatted).collect(Collectors.joining()); }
  final String q = "ab";
  String g(Stream<String> s) { return s.map(q::formatted).map(this.q::concat).collect(Collectors.joining()); }
  java.util.function.IntSupplier h(final int k) { final Integer z = 5; return z::intValue; }
}
