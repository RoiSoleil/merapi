import java.util.*;
class A<T extends Number> {
  boolean a(String s, Object o, List<String> l, ArrayList<String> al, T t, String[] sa, int[] ia, List r, List<?> w, List<? extends Number> x, A<T> z) {
    return s instanceof String || s instanceof Object || (s instanceof CharSequence) || o instanceof String || o instanceof Object || l instanceof List
      || l instanceof List<String> || al instanceof List<String> || al instanceof List || t instanceof Number || t instanceof Object || t instanceof Integer
      || sa instanceof Object[] || sa instanceof String[] || ia instanceof int[] || ia instanceof Object || r instanceof List || r instanceof Collection
      || w instanceof List<?> || w instanceof List || x instanceof List<? extends Number> || x instanceof Collection<?> || null instanceof Object || l instanceof ArrayList
      || s instanceof String q && q != null || this instanceof A || z instanceof A<T> || a() instanceof String || (String) o instanceof String || s instanceof Comparable<String> || al instanceof RandomAccess;
  }
  String a() { return null; }
  <U extends Runnable & List<String>> boolean b(U u) { return u instanceof Runnable || u instanceof List || u instanceof List<String> || u instanceof Object; }
  @SuppressWarnings("cast") boolean c(String s) { return s instanceof String; }
}
