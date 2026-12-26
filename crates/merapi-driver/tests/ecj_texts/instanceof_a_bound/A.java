import java.util.*;
class A {
  <U extends Runnable & List<String>> boolean b(U u) { return u instanceof List<String>; }
  <V extends List<String> & Runnable> boolean c(V v) { return v instanceof List<String>; }
}
