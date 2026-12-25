package intersections;
public class Main { interface I1 { String toString(); default int x() { return 1; } } interface I2 { int hashCode(); boolean equals(Object o); }
 static class R implements I1, I2 { public String toString() { return "r"; } public int hashCode() { return 4; } }
 static <T extends I2 & I1> String tv(T t) { return t.toString() + t.hashCode() + t.equals(t); }
 static <T extends I1 & I2> String tw(T t) { return t.toString() + t.hashCode() + t.equals(t); }
 static <T extends I2> String tx(T t) { return t.toString() + t.hashCode() + t.equals(t); }
 static String ty(I2 t, I1 u) { return t.toString() + t.hashCode() + t.equals(t) + u.hashCode() + u.toString(); }
 static <T extends I1 & I2> void tz(T t) { java.util.function.Supplier<Object> s = t::hashCode, w = t::toString; System.out.println(s.get() + "" + w.get()); }
 public static void main(String[] a) { System.out.println(tv(new R()) .length()+ tw(new R()).length() + tx(new R()).length() + ty(new R(), new R()).length()); tz(new R()); } }
