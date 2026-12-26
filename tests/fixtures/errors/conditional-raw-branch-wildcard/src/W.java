import java.util.*;
class W {
 static <A> A id(A a) { return a; }
 static List<?> any() { return null; }
 void m(int k, boolean b, List<?> w, List<? extends Number> n, List<String> p, List<Integer> i, List r, ArrayList ar, List<Optional<String>> l) {
  var z = switch (k) { case 0 -> w; case 1 -> p; default -> r; };
  List<Integer> q = z;
  var z2 = switch (k) { case 0 -> n; case 1 -> p; default -> r; };
  List<Integer> q2 = z2;
  var z3 = switch (k) { case 0 -> any(); case 1 -> p; default -> r; };
  List<Integer> q3 = z3;
  var z4 = b ? r : b ? w : p;
  List<Integer> q4 = z4;
  var y = switch (k) { case 0 -> ar; case 1 -> p; default -> id(b ? List.of() : id(l)); };
  y.zz();
  (b ? w : r).zz();
  (b ? r : w).zz();
  (b ? n : i).zz();
  (b ? i : n).zz();
  (switch (k) { case 0 -> n; default -> i; }).zz();
  (switch (k) { case 0 -> w; default -> r; }).zz();
  (switch (k) { case 0 -> w; case 1 -> r; default -> null; }).zz();
 }
}
